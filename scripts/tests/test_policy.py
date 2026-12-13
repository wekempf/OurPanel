"""Fast pure policy tests; no Git, Cargo, tools or network required."""

from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from guardrails import policy_error


class PolicyTests(unittest.TestCase):
    def test_accepts_scopes_breaking_changes_and_bodies(self):
        for message in [
            "feat(calendar): add today view",
            "fix(http-v2)!: reject invalid requests\n\nBREAKING CHANGE: reject empty requests\n",
            "revert(calendar): revert today view",
            "chore(merge): merge main",
            "docs(plan): " + "a" * 59 + "é",  # exactly 72 characters
        ]:
            with self.subTest(message=message):
                self.assertIsNone(policy_error(message))

    def test_rejects_invalid_project_policy(self):
        for message in [
            "", "feat: add view", "Feat(ui): add view", "feat(UI): add view",
            "feat(): add view", "feat(ui): ", "feat(ui):  add view",
            "feat(ui): add view ", "feat(ui): add\tview", "feat(ui): add view\nbody",
            "docs(plan): " + "a" * 62,
            "fixup! feat(ui): add view", "Merge branch 'main'", "Revert \"old change\"",
        ]:
            with self.subTest(message=message):
                self.assertIsNotNone(policy_error(message))


if __name__ == "__main__":
    unittest.main()
