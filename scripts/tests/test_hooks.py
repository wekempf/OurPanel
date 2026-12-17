"""Isolated Git integration tests with real hooks and a recording Cargo stub."""

import os
from pathlib import Path
from secrets import token_hex
import shutil
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]


class HookTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory(prefix="ourpanel-hooks-")
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.env = {key: value for key, value in os.environ.items() if not key.startswith(("GIT_", "LEFTHOOK"))}
        self.env.update({
            "GIT_CONFIG_GLOBAL": os.devnull,
            "GIT_CONFIG_NOSYSTEM": "1",
            "MISE_TRUSTED_CONFIG_PATHS": str(self.root),
        })
        for path in [
            "mise.toml", "lefthook.yml", "scripts/guardrails.py", "scripts/tests/test_policy.py",
            "package.json", "web/assets/display.ts", "web/tests/display.test.ts",
        ]:
            target = self.root / path
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ROOT / path, target)
        (self.root / ".gitignore").write_text("__pycache__/\n/tools/\n/cargo-calls\n", encoding="utf-8")
        self.calls = self.root / "cargo-calls"
        tools = self.root / "tools"
        tools.mkdir()
        cargo = tools / "cargo"
        cargo.write_text('#!/bin/sh\nprintf "%s\\n" "$*" >> cargo-calls\nexit "${TEST_CARGO_EXIT:-0}"\n', encoding="utf-8")
        cargo.chmod(0o755)
        self.env["PATH"] = str(tools) + os.pathsep + self.env["PATH"]
        self.call("git", "init", "--initial-branch=main")
        self.call("git", "config", "user.name", token_hex(8))
        self.call("git", "config", "user.email", f"{token_hex(8)}@example.invalid")
        self.call("mise", "exec", "--", "lefthook", "install")
        self.call("git", "add", ".")

    def call(self, *args, check=True):
        return subprocess.run(args, cwd=self.root, env=self.env, capture_output=True,
                              text=True, timeout=30, check=check)

    def test_invalid_message_leaves_head_unborn(self):
        invalid = "invalid message"

        commit = self.call("git", "commit", "-m", invalid, check=False)
        head = self.call("git", "rev-parse", "--verify", "HEAD", check=False)

        self.assertNotEqual(commit.returncode, 0)
        self.assertNotEqual(head.returncode, 0)

    def test_valid_commit_runs_fast_checks_only_and_leaves_clean_tree(self):
        valid = "test(hooks): verify installation"

        commit = self.call("git", "commit", "-m", valid, check=False)
        status = self.call("git", "status", "--porcelain")

        self.assertEqual(commit.returncode, 0, commit.stdout + commit.stderr)
        with self.subTest('fast checks only'):
            self.assertEqual(self.calls.read_text().splitlines(), [
                "fmt --all --check",
                "clippy --locked --offline --all-targets -- -D warnings",
                "nextest run --locked --offline --lib --bins",
            ])
        with self.subTest('clean working tree'):
            self.assertEqual(status.stdout, "")

    def test_cargo_failure_blocks_commit(self):
        self.env["TEST_CARGO_EXIT"] = "1"

        commit = self.call("git", "commit", "-m", "test(hooks): reject failing checks", check=False)
        head = self.call("git", "rev-parse", "--verify", "HEAD", check=False)

        with self.subTest('commit rejected'):
            self.assertNotEqual(commit.returncode, 0)
        with self.subTest('no commit created'):
            self.assertNotEqual(head.returncode, 0)
        with self.subTest('checks stopped after formatting failed'):
            self.assertEqual(self.calls.read_text().splitlines(), ["fmt --all --check"])

    def test_unstaged_work_blocks_commit_without_changing_index_or_worktree(self):
        config = self.root / "lefthook.yml"
        unstaged = config.read_text() + f"\n# {token_hex(8)}\n"
        config.write_text(unstaged)
        before = self.call("git", "write-tree").stdout

        commit = self.call("git", "commit", "-m", "test(hooks): reject unstaged changes", check=False)
        after = self.call("git", "write-tree").stdout

        with self.subTest('commit rejected'):
            self.assertNotEqual(commit.returncode, 0)
        with self.subTest('index preserved'):
            self.assertEqual(after, before)
        with self.subTest('working copy preserved'):
            self.assertEqual(config.read_text(), unstaged)
        with self.subTest('no Cargo invocation'):
            self.assertFalse(self.calls.exists())

    def test_untracked_work_blocks_commit_before_cargo(self):
        (self.root / "untracked template.html").write_text(token_hex(8))

        commit = self.call("git", "commit", "-m", "test(hooks): reject untracked input", check=False)

        self.assertNotEqual(commit.returncode, 0)
        self.assertFalse(self.calls.exists())

    def test_cocogitto_rejects_unknown_type_with_valid_project_shape(self):
        unknown_type = "nonsense(hooks): reject unknown type"

        commit = self.call("git", "commit", "-m", unknown_type, check=False)

        self.assertNotEqual(commit.returncode, 0)
        self.assertIn("cocogitto rejected", commit.stdout + commit.stderr)

    def test_range_accepts_breaking_change_accepted_by_hooks(self):
        self.call("git", "commit", "-m", "test(hooks): establish base")
        base = self.call("git", "rev-parse", "HEAD").stdout.strip()
        breaking = "fix(hooks)!: change behavior\n\nBREAKING CHANGE: synthetic behavior"
        self.call("git", "commit", "--allow-empty", "-m", breaking)

        result = self.call("mise", "exec", "--", "python3", "scripts/guardrails.py", "range", base, "HEAD", check=False)

        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_range_rejects_invalid_message_in_incoming_history(self):
        self.call("git", "commit", "-m", "test(hooks): establish base")
        base = self.call("git", "rev-parse", "HEAD").stdout.strip()
        incoming = self.call("git", "commit-tree", "HEAD^{tree}", "-p", base, "-m", "invalid message").stdout.strip()

        result = self.call("mise", "exec", "--", "python3", "scripts/guardrails.py", "range", base, incoming, check=False)

        self.assertNotEqual(result.returncode, 0)
        self.assertIn("Commit message", result.stderr)


if __name__ == "__main__":
    unittest.main()
