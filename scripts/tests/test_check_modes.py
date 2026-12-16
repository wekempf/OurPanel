import sys
from pathlib import Path
import unittest
from unittest.mock import call, patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import guardrails


class CheckModeTests(unittest.TestCase):
    @patch('guardrails.run')
    def test_local_checks_only_execute_library_and_binary_unit_tests(self, run):
        guardrails.checks(staged=False, integration=False)

        commands = [command for command in run.call_args_list if command.args[1] in ('nextest', 'test')
                    and command.args[0] == 'cargo']
        self.assertEqual(commands, [call('cargo', 'nextest', 'run', '--locked', '--offline', '--lib', '--bins')])

    @patch('guardrails.run')
    def test_ci_checks_all_targets_and_documentation_examples(self, run):
        guardrails.checks(staged=False, integration=True)

        run.assert_has_calls([
            call('cargo', 'nextest', 'run', '--locked', '--offline', '--all-targets'),
            call('cargo', 'test', '--locked', '--offline', '--doc'),
        ])
