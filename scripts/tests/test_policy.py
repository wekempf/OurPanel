from pathlib import Path
from secrets import token_hex
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from guardrails import policy_error


class PolicyTests(unittest.TestCase):
    def test_accepts_scopes_breaking_changes_and_bodies(self):
        valid = [
            "feat(calendar): add today view",
            "fix(http-v2)!: reject invalid requests\n\nBREAKING CHANGE: reject empty requests\n",
            "revert(calendar): revert today view",
            "chore(merge): merge main",
        ]

        errors = [policy_error(message) for message in valid]

        for message, error in zip(valid, errors):
            self.assertIsNone(error, message)

    def test_accepts_72_characters_even_when_the_last_character_is_multibyte(self):
        summary = "docs(plan): " + token_hex(30)[:59] + "é"

        error = policy_error(summary)

        self.assertIsNone(error)

    def test_rejects_73_characters(self):
        summary = "docs(plan): " + token_hex(31)[:61]

        error = policy_error(summary)

        self.assertEqual(error, "summary must be at most 72 characters")

    def test_rejects_malformed_summaries(self):
        invalid = [
            "", "feat: add view", "Feat(ui): add view", "feat(UI): add view",
            "feat(): add view", "feat(ui): ", "feat(ui):  add view",
            "feat(ui): add view ", "feat(ui): add\tview",
            "fixup! feat(ui): add view", "Merge branch 'main'", 'Revert "old change"',
        ]

        errors = [policy_error(message) for message in invalid]

        for message, error in zip(invalid, errors):
            self.assertIsNotNone(error, message)

    def test_rejects_body_without_blank_line(self):
        message = f"feat(ui): add view\n{token_hex(8)}"

        error = policy_error(message)

        self.assertEqual(error, "separate the summary and body with a blank line")


if __name__ == "__main__":
    unittest.main()
