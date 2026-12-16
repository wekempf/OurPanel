"""Validate GitHub event messages without interpolating untrusted text into a shell."""

import json
import os
from pathlib import Path
import re
import subprocess
import sys

from guardrails import run, validate_message, validate_range


def sha(value):
    if not re.fullmatch(r"[0-9a-f]{40}", value):
        raise ValueError("Expected a GitHub commit SHA")
    return value


def missing_previous_tip(event, base):
    if event.get("forced") is not True or not event.get("ref", "").startswith("refs/heads/feature/"):
        return False
    try:
        run("git", "rev-parse", "--verify", "--quiet", f"{base}^{{commit}}", capture_output=True)
    except subprocess.CalledProcessError as error:
        if error.returncode != 1:
            raise
        return True
    return False


def main():
    event = json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_text(encoding="utf-8"))
    kind = os.environ["GITHUB_EVENT_NAME"]
    if kind == "pull_request":
        pr = event["pull_request"]
        validate_message(pr["title"])
        validate_range(sha(pr["base"]["sha"]), sha(pr["head"]["sha"]))
    elif kind == "push":
        head = sha(event["after"])
        if head == "0" * 40:  # branch deletion has no new commits
            return
        base = sha(event["before"])
        if base == "0" * 40 or missing_previous_tip(event, base):
            # A fresh checkout may lack the discarded tip after a rebase.
            # Check the whole feature branch, not just the replacement HEAD.
            base = run("git", "merge-base", "origin/main", head, capture_output=True, text=True).stdout.strip()
        validate_range(base, head)
    elif kind == "workflow_dispatch":
        validate_message(run("git", "show", "-s", "--format=%B", "HEAD", capture_output=True, text=True).stdout)
    else:
        raise ValueError(f"Unsupported CI event: {kind}")


if __name__ == "__main__":
    try:
        main()
    except (ValueError, KeyError, OSError, subprocess.CalledProcessError) as error:
        print(f"Commit policy: {error}", file=sys.stderr)
        sys.exit(1)
