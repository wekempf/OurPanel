"""Shared local/CI checks. Python standard library only; no application runtime dependency."""

import argparse
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile


SUMMARY = re.compile(r"[a-z]+\([a-z][a-z0-9-]*\)!?: \S(?:.*\S)?")


def policy_error(message):
    lines = message.splitlines()
    summary = lines[0] if lines else ""
    if len(summary) > 72:
        return "summary must be at most 72 characters"
    if not SUMMARY.fullmatch(summary):
        return "use lowercase type(scope): description; scope uses lowercase letters, digits or hyphens"
    if any(ord(char) < 32 or ord(char) == 127 for char in summary):
        return "summary must not contain control characters"
    if len(lines) > 1 and lines[1]:
        return "separate the summary and body with a blank line"
    return None


def run(*args, **kwargs):
    return subprocess.run(args, check=True, **kwargs)


def validate_message(message):
    error = policy_error(message)
    if error:
        raise ValueError(f"Commit message: {error}. Example: feat(calendar): add today view")
    # Do not expose messages in command lines or print cog's author/message output.
    with tempfile.TemporaryDirectory(prefix="ourpanel-message-") as directory:
        path = Path(directory) / "message"
        path.write_text(message, encoding="utf-8")
        # Even for verify, cocogitto 7 reads a Git identity to format its output.
        (path.parent / ".gitconfig").write_text(
            "[user]\nname = Commit validation\nemail = validation@example.invalid\n", encoding="utf-8"
        )
        result = subprocess.run(
            ["cog", "verify", "--file", str(path)],
            env={**os.environ, "HOME": directory, "XDG_CONFIG_HOME": directory},
            capture_output=True,
        )
    if result.returncode not in (0, 1):
        raise ValueError(f"Commit validation: cocogitto failed (return code {result.returncode})")
    if result.returncode == 1:
        raise ValueError("Commit message: cocogitto rejected Conventional Commit syntax/type; run cog verify --file <message-file> for details")


def require_index_matches_worktree():
    # Reject ALL differences, not just partially staged paths: an unstaged module
    # or untracked template can make staged code compile when the commit cannot.
    dirty = subprocess.run(["git", "diff", "--quiet", "--exit-code"]).returncode
    if dirty not in (0, 1):
        raise ValueError("Could not compare the working tree with the index")
    untracked = run(
        "git", "ls-files", "--others", "--exclude-standard", "-z", capture_output=True
    ).stdout
    unmerged = run("git", "ls-files", "--unmerged", "-z", capture_output=True).stdout
    if dirty or untracked or unmerged:
        raise ValueError(
            "Checks require the index and working tree to match, with no untracked non-ignored files. "
            "Stage intended files or manually set unrelated work aside; hooks never stash or stage files."
        )


def checks(staged, integration):
    if staged:
        require_index_matches_worktree()
    run(sys.executable, "-m", "unittest", "discover", "-s", "scripts/tests", "-p", "test_policy.py")
    run("npm", "test", "--offline")
    run("cargo", "fmt", "--all", "--check")
    run("cargo", "clippy", "--locked", "--offline", "--all-targets", "--", "-D", "warnings")
    targets = ["--all-targets"] if integration else ["--lib", "--bins"]
    run("cargo", "nextest", "run", "--locked", "--offline", *targets)
    if integration:
        run("cargo", "test", "--locked", "--offline", "--doc")
    if staged:
        require_index_matches_worktree()


def validate_range(base, head):
    commits = run("git", "rev-list", f"{base}..{head}", capture_output=True, text=True).stdout.splitlines()
    for commit in commits:
        message = run("git", "show", "-s", "--format=%B", commit, capture_output=True, text=True).stdout
        try:
            validate_message(message)
        except ValueError as error:
            raise ValueError(f"Commit {commit}: {error}") from error
    print(f"Validated {len(commits)} commit messages")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    check = commands.add_parser("check")
    mode = check.add_mutually_exclusive_group()
    mode.add_argument("--staged", action="store_true")
    mode.add_argument("--integration", action="store_true")
    message = commands.add_parser("message")
    message.add_argument("file", type=Path)
    history = commands.add_parser("range")
    history.add_argument("base")
    history.add_argument("head")
    args = parser.parse_args()
    try:
        if args.command == "check":
            checks(args.staged, args.integration)
        elif args.command == "message":
            validate_message(args.file.read_text(encoding="utf-8"))
        else:
            validate_range(args.base, args.head)
    except (ValueError, OSError, subprocess.CalledProcessError) as error:
        print(f"Guardrails: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
