import json
import os
from pathlib import Path
from secrets import token_hex
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import ci_messages


class ValidatorTests(unittest.TestCase):
    def test_valid_message_needs_no_runner_git_identity(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            env = {key: value for key, value in os.environ.items() if not key.startswith("GIT_")}
            env.update(HOME=directory, XDG_CONFIG_HOME=directory, GIT_CONFIG_NOSYSTEM="1")
            subprocess.run(["git", "init", "--quiet"], cwd=root, env=env, check=True)
            config = root / ".git/config"
            before = config.read_bytes()
            message = root / "message"
            message.write_text(f"fix(ci): validate {token_hex(8)}", encoding="utf-8")
            validator = Path(ci_messages.__file__).with_name("guardrails.py")

            result = subprocess.run([sys.executable, validator, "message", message],
                                    cwd=root, env=env, capture_output=True, text=True, timeout=10)

            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual({'repository': config.read_bytes(), 'created_global': (root / '.gitconfig').exists()},
                             {'repository': before, 'created_global': False})

    @patch("guardrails.subprocess.run")
    def test_validator_crash_is_not_reported_as_a_policy_rejection(self, run):
        run.return_value.returncode = -6
        message = f"fix(ci): validate {token_hex(8)}"

        with self.assertRaisesRegex(ValueError, "cocogitto failed.*-6"):
            ci_messages.validate_message(message)


class EventTests(unittest.TestCase):
    def dispatch(self, kind, payload):
        with tempfile.TemporaryDirectory(prefix="ourpanel-event-") as directory:
            path = Path(directory) / "event.json"
            path.write_text(json.dumps(payload), encoding="utf-8")
            with patch.dict(os.environ, {"GITHUB_EVENT_NAME": kind, "GITHUB_EVENT_PATH": str(path)}):
                ci_messages.main()

    @patch("ci_messages.validate_range")
    @patch("ci_messages.validate_message")
    def test_pr_checks_the_literal_title(self, message, history):
        title = "feat(ui): show $(untrusted) text"
        pr = {"title": title, "base": {"sha": token_hex(20)}, "head": {"sha": token_hex(20)}}

        self.dispatch("pull_request", {"pull_request": pr})

        message.assert_called_once_with(title)

    @patch("ci_messages.validate_range")
    @patch("ci_messages.validate_message")
    def test_pr_checks_actual_head_not_synthetic_merge(self, message, history):
        base, head = f"aa{token_hex(19)}", f"bb{token_hex(19)}"
        pr = {"title": f"feat(ui): show {token_hex(8)}", "base": {"sha": base}, "head": {"sha": head}}

        self.dispatch("pull_request", {"pull_request": pr})

        history.assert_called_once_with(base, head)

    @patch("ci_messages.validate_range")
    def test_existing_push_checks_new_history(self, history):
        before, after = f"aa{token_hex(19)}", f"bb{token_hex(19)}"

        self.dispatch("push", {"before": before, "after": after})

        history.assert_called_once_with(before, after)

    @patch("ci_messages.validate_range")
    @patch("ci_messages.run")
    def test_new_branch_uses_main_merge_base(self, run, history):
        head, merge_base = f"bb{token_hex(19)}", f"cc{token_hex(19)}"
        run.return_value.stdout = merge_base + "\n"
        new_branch = {"before": "0" * 40, "after": head}

        self.dispatch("push", new_branch)

        run.assert_called_once_with("git", "merge-base", "origin/main", head, capture_output=True, text=True)
        history.assert_called_once_with(merge_base, head)

    @patch("ci_messages.validate_range")
    @patch("ci_messages.run")
    def test_rebased_feature_without_old_tip_checks_entire_branch(self, run, history):
        before, after, base = (prefix + token_hex(19) for prefix in ("aa", "bb", "cc"))
        event = {"before": before, "after": after, "forced": True, "ref": f"refs/heads/feature/{token_hex()}"}
        run.side_effect = [subprocess.CalledProcessError(1, "git"),
                           subprocess.CompletedProcess("git", 0, stdout=base + "\n")]

        self.dispatch("push", event)

        self.assertEqual(run.call_args_list[0].args[-1], f"{before}^{{commit}}")
        run.assert_called_with("git", "merge-base", "origin/main", after, capture_output=True, text=True)
        history.assert_called_once_with(base, after)

    @patch("ci_messages.validate_range")
    @patch("ci_messages.run")
    def test_forced_feature_with_available_old_tip_keeps_original_range(self, run, history):
        before, after = f"aa{token_hex(19)}", f"bb{token_hex(19)}"
        event = {"before": before, "after": after, "forced": True, "ref": f"refs/heads/feature/{token_hex()}"}

        self.dispatch("push", event)

        history.assert_called_once_with(before, after)

    @patch("ci_messages.validate_range")
    @patch("ci_messages.run")
    def test_forced_main_push_never_falls_back_to_main(self, run, history):
        before, after = f"aa{token_hex(19)}", f"bb{token_hex(19)}"
        event = {"before": before, "after": after, "forced": True, "ref": "refs/heads/main"}

        self.dispatch("push", event)

        run.assert_not_called()
        history.assert_called_once_with(before, after)

    @patch("ci_messages.run")
    def test_git_probe_failure_stops_validation(self, run):
        event = {"before": f"aa{token_hex(19)}", "after": f"bb{token_hex(19)}",
                 "forced": True, "ref": f"refs/heads/feature/{token_hex()}"}
        run.side_effect = subprocess.CalledProcessError(128, "git")

        with self.assertRaises(subprocess.CalledProcessError):
            self.dispatch("push", event)

        run.assert_called_once()

    @patch("ci_messages.validate_range")
    def test_branch_deletion_has_no_commits(self, history):
        deletion = {"before": f"aa{token_hex(19)}", "after": "0" * 40}

        self.dispatch("push", deletion)

        history.assert_not_called()

    def test_rejects_invalid_revision(self):
        invalid = {"before": "--all", "after": f"bb{token_hex(19)}"}

        with self.assertRaisesRegex(ValueError, "Expected a GitHub commit SHA"):
            self.dispatch("push", invalid)

    @patch("ci_messages.validate_message")
    @patch("ci_messages.run")
    def test_manual_run_validates_head(self, run, message):
        head_message = f"test(hooks): verify {token_hex(8)}\n"
        run.return_value.stdout = head_message

        self.dispatch("workflow_dispatch", {})

        run.assert_called_once_with("git", "show", "-s", "--format=%B", "HEAD", capture_output=True, text=True)
        message.assert_called_once_with(head_message)


if __name__ == "__main__":
    unittest.main()
