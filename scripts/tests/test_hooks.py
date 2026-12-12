"""Isolated Git/tool integration tests. Requires mise, Lefthook and cocogitto.

Cargo is a recording stub here: application checks run separately on real code.
"""

import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]


class HookTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix="ourpanel-hooks-")
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.env = {key: value for key, value in os.environ.items() if not key.startswith(("GIT_", "LEFTHOOK"))}
        self.env.update({
            "GIT_CONFIG_GLOBAL": os.devnull,
            "GIT_CONFIG_NOSYSTEM": "1",
            "MISE_TRUSTED_CONFIG_PATHS": str(self.root),
        })
        for path in ["mise.toml", "lefthook.yml", "scripts/guardrails.py", "scripts/tests/test_policy.py"]:
            target = self.root / path
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ROOT / path, target)
        (self.root / ".gitignore").write_text("__pycache__/\n/tools/\n/cargo-calls\n", encoding="utf-8")
        tools = self.root / "tools"
        tools.mkdir()
        cargo = tools / "cargo"
        cargo.write_text('#!/bin/sh\nprintf "%s\\n" "$*" >> cargo-calls\nexit "${TEST_CARGO_EXIT:-0}"\n', encoding="utf-8")
        cargo.chmod(0o755)
        self.env["PATH"] = str(tools) + os.pathsep + self.env["PATH"]
        self.call("git", "init", "--initial-branch=main")
        self.call("git", "config", "user.name", "Hook Test")
        self.call("git", "config", "user.email", "hook-test@example.invalid")
        self.call("mise", "exec", "--", "lefthook", "install")
        self.call("git", "add", ".")

    def call(self, *args, success=True):
        result = subprocess.run(args, cwd=self.root, env=self.env, capture_output=True, text=True, timeout=30)
        if success:
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        else:
            self.assertNotEqual(result.returncode, 0, result.stdout + result.stderr)
        return result

    def test_real_commit_rejection_and_acceptance(self):
        self.call("git", "commit", "-m", "invalid message", success=False)
        self.call("git", "rev-parse", "--verify", "HEAD", success=False)
        self.call("git", "commit", "-m", "test(hooks): verify installation")
        calls = (self.root / "cargo-calls").read_text().splitlines()
        self.assertEqual(calls[:3], [
            "fmt --all --check",
            "clippy --locked --offline --all-targets -- -D warnings",
            "test --locked --offline --all-targets",
        ])
        self.call("git", "status", "--porcelain")
        self.assertEqual(self.call("git", "status", "--porcelain").stdout, "")

    def test_cargo_failure_blocks_commit(self):
        self.env["TEST_CARGO_EXIT"] = "1"
        self.call("git", "commit", "-m", "test(hooks): reject failing checks", success=False)
        self.call("git", "rev-parse", "--verify", "HEAD", success=False)
        self.assertEqual((self.root / "cargo-calls").read_text().splitlines(), ["fmt --all --check"])

    def test_unstaged_and_untracked_work_is_not_silently_checked(self):
        config = self.root / "lefthook.yml"
        original = config.read_text()
        config.write_text(original + "\n# unstaged\n")
        before = self.call("git", "write-tree").stdout
        self.call("git", "commit", "-m", "test(hooks): reject unstaged changes", success=False)
        self.assertEqual(before, self.call("git", "write-tree").stdout)
        self.assertFalse((self.root / "cargo-calls").exists())
        self.assertEqual(config.read_text(), original + "\n# unstaged\n")
        config.write_text(original)
        (self.root / "untracked template.html").write_text("synthetic")
        self.call("git", "commit", "-m", "test(hooks): reject untracked input", success=False)
        self.assertFalse((self.root / "cargo-calls").exists())

    def test_cocogitto_and_range_use_same_validator(self):
        # Valid project shape, but not a Conventional Commit type accepted by cog.
        self.call("git", "commit", "-m", "nonsense(hooks): reject unknown type", success=False)
        self.call("git", "commit", "-m", "test(hooks): establish base")
        base = self.call("git", "rev-parse", "HEAD").stdout.strip()
        self.call("git", "commit", "--allow-empty", "-m", "fix(hooks)!: change behavior\n\nBREAKING CHANGE: synthetic behavior")
        self.call("mise", "exec", "--", "python3", "scripts/guardrails.py", "range", base, "HEAD")
        # Explicit bypass in this disposable fixture demonstrates CI catches it.
        self.call("git", "-c", "core.hooksPath=/dev/null", "commit", "--allow-empty", "-m", "invalid bypass")
        self.call("mise", "exec", "--", "python3", "scripts/guardrails.py", "range", base, "HEAD", success=False)


if __name__ == "__main__":
    unittest.main()
