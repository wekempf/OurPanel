"""Event-policy tests use synthetic payloads; no GitHub/network dependencies."""

import json
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import ci_messages


class EventTests(unittest.TestCase):
    def event(self, kind, payload):
        with tempfile.TemporaryDirectory(prefix="ourpanel-event-") as directory:
            path = Path(directory) / "event.json"
            path.write_text(json.dumps(payload), encoding="utf-8")
            with patch.dict(os.environ, {"GITHUB_EVENT_NAME": kind, "GITHUB_EVENT_PATH": str(path)}):
                ci_messages.main()

    @patch("ci_messages.validate_range")
    @patch("ci_messages.validate_message")
    def test_pr_checks_title_and_actual_head_not_synthetic_merge(self, message, history):
        title = "feat(ui): show $(untrusted) text"
        self.event("pull_request", {"pull_request": {
            "title": title, "base": {"sha": "a" * 40}, "head": {"sha": "b" * 40},
        }})
        message.assert_called_once_with(title)
        history.assert_called_once_with("a" * 40, "b" * 40)

    @patch("ci_messages.validate_range")
    def test_existing_push_checks_new_history(self, history):
        self.event("push", {"before": "a" * 40, "after": "b" * 40})
        history.assert_called_once_with("a" * 40, "b" * 40)

    @patch("ci_messages.validate_range")
    @patch("ci_messages.run")
    def test_new_branch_uses_main_merge_base(self, run, history):
        run.return_value.stdout = "c" * 40 + "\n"
        self.event("push", {"before": "0" * 40, "after": "b" * 40})
        history.assert_called_once_with("c" * 40, "b" * 40)

    @patch("ci_messages.validate_range")
    def test_branch_deletion_has_no_commits(self, history):
        self.event("push", {"before": "a" * 40, "after": "0" * 40})
        history.assert_not_called()

    def test_rejects_invalid_revision(self):
        with self.assertRaises(ValueError):
            self.event("push", {"before": "--all", "after": "b" * 40})

    @patch("ci_messages.validate_message")
    @patch("ci_messages.run")
    def test_manual_run_validates_head(self, run, message):
        run.return_value.stdout = "test(hooks): verify manual run\n"
        self.event("workflow_dispatch", {})
        message.assert_called_once_with(run.return_value.stdout)


if __name__ == "__main__":
    unittest.main()
