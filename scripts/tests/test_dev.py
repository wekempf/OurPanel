import json
from pathlib import Path
from secrets import token_hex
import sys
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import dev


class DevelopmentStackTests(unittest.TestCase):
    @patch("dev.compose")
    def test_missing_upcoming_profile_stops_before_compose(self, compose):
        with patch.object(sys, "argv", ["dev.py", "up"]), patch.object(dev, "UPCOMING_PROFILE") as profile:
            profile.is_file.return_value = False

            with self.assertRaisesRegex(SystemExit, "deploy/toggles/upcoming.toml"):
                dev.main()

        compose.assert_not_called()

    def test_another_services_telemetry_does_not_make_ourpanel_ready(self):
        other = {"name": token_hex(8), "hasLogs": True, "hasTraces": True, "hasMetrics": True}

        missing = dev.missing_signals([other])

        self.assertEqual(missing, ["logs", "traces", "metrics"])

    @patch("dev.time.sleep")
    @patch("dev.time.monotonic", side_effect=[0, 1, 46])
    @patch("dev.get")
    def test_readiness_timeout_identifies_missing_metrics(self, get, clock, sleep):
        partial = [{"name": "ourpanel", "hasLogs": True, "hasTraces": True, "hasMetrics": False}]
        get.side_effect = [b"", b"ok\n", json.dumps(partial)]

        with self.assertRaisesRegex(TimeoutError, "OurPanel signals in Aspire: metrics"):
            dev.wait_until_ready()

    @patch("dev.subprocess.run")
    def test_normal_teardown_preserves_volumes(self, run):
        with patch.object(sys, "argv", ["dev.py", "down"]):
            dev.main()

        command = run.call_args.args[0]
        teardown = set(command).intersection({'down', '--volumes', '-v'})

        self.assertEqual(teardown, {'down'})

    @patch("dev.subprocess.run")
    def test_reset_is_scoped_to_this_checkout(self, run):
        with patch.object(sys, "argv", ["dev.py", "reset"]):
            dev.main()

        command = run.call_args.args[0]
        project = command[command.index('-p') + 1]

        self.assertEqual({'provider': command[0], 'project': project},
                         {'provider': 'podman-compose', 'project': dev.PROJECT})

    @patch("dev.subprocess.run")
    def test_reset_explicitly_removes_volumes(self, run):
        with patch.object(sys, "argv", ["dev.py", "reset"]):
            dev.main()

        command = run.call_args.args[0]
        teardown = set(command).intersection({'down', '--volumes'})

        self.assertEqual(teardown, {'down', '--volumes'})


if __name__ == "__main__":
    unittest.main()
