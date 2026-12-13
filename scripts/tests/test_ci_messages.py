import json
import os
from pathlib import Path
from secrets import token_hex
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import ci_messages


class EventTests(unittest.TestCase):
    def dispatch(self, kind, payload):
        with tempfile.TemporaryDirectory(prefix="ourpanel-event-") as directory:
            path = Path(directory) / "event.json"
            path.write_text(json.dumps(payload), encoding="utf-8")
            with patch.dict(os.environ, {"GITHUB_EVENT_NAME": kind, "GITHUB_EVENT_PATH": str(path)}):
                ci_messages.main()

    @patch("ci_messages.validate_range")
    @patch("ci_messages.validate_message")
    def test_pr_checks_title_and_actual_head_not_synthetic_merge(self, message, history):
        title = "feat(ui): show $(untrusted) text"
        base, head = f"aa{token_hex(19)}", f"bb{token_hex(19)}"
        pr = {"title": title, "base": {"sha": base}, "head": {"sha": head}}

        self.dispatch("pull_request", {"pull_request": pr})

        message.assert_called_once_with(title)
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
