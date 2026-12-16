"""Run this checkout's rootless development stack using the pinned Compose provider."""

import argparse
from hashlib import sha256
from http.client import HTTPConnection, HTTPException
import json
import os
from pathlib import Path
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parents[1]
PROJECT = "ourpanel-dev-" + sha256(os.fsencode(ROOT)).hexdigest()[:12]
COMPOSE = [
    "podman-compose", "--in-pod=false", "--env-file", os.devnull,
    "-p", PROJECT, "-f", "deploy/dev/compose.yaml",
]
DASHBOARD = 18888
UPCOMING_PROFILE = ROOT / "deploy/toggles/upcoming.toml"


def compose(*args):
    subprocess.run([*COMPOSE, *args], cwd=ROOT, check=True,
                   env={**os.environ, "OURPANEL_DEV_PROJECT": PROJECT})


def get(port, path):
    connection = HTTPConnection("127.0.0.1", port, timeout=1)
    try:
        connection.request("GET", path)
        response = connection.getresponse()
        if response.status != 200:
            raise HTTPException(f"HTTP {response.status}")
        return response.read(65536)
    finally:
        connection.close()


def missing_signals(resources):
    expected = {"hasLogs": "logs", "hasTraces": "traces", "hasMetrics": "metrics"}
    for resource in resources:
        if resource.get("name") == "ourpanel":
            return [label for key, label in expected.items() if not resource.get(key)]
    return list(expected.values())


def wait_until_ready():
    deadline = time.monotonic() + 45
    pending = "development stack"
    app_ready = False
    while time.monotonic() < deadline:
        try:
            pending = "Collector health on port 13133"
            get(13133, "/")
            if not app_ready:
                pending = "OurPanel health on port 3000"
                if get(3000, "/health") != b"ok\n":
                    raise HTTPException("unexpected health response")
                app_ready = True
            pending = "Aspire telemetry API on port 18888"
            resources = json.loads(get(DASHBOARD, "/api/telemetry/resources"))
            missing = missing_signals(resources)
            if not missing:
                pending = "OurPanel health on port 3000"
                if get(3000, "/health") == b"ok\n":
                    return
                raise HTTPException("unexpected health response")
            pending = "OurPanel signals in Aspire: " + ", ".join(missing)
        except (HTTPException, OSError, ValueError) as error:
            pending += f" ({type(error).__name__})"
        time.sleep(0.5)
    raise TimeoutError(f"Timed out waiting for {pending}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=["up", "logs", "down", "reset"])
    action = parser.parse_args().action
    if action == "logs":
        compose("logs", "--tail", "100", "--follow")
    elif action == "down":
        compose("down", "--timeout", "15")
    elif action == "reset":
        compose("down", "--timeout", "15", "--volumes")
    else:
        if not UPCOMING_PROFILE.is_file():
            sys.exit("Missing release profile: deploy/toggles/upcoming.toml. Restore it before starting the stack.")
        compose("up", "--build", "--force-recreate", "--detach")
        print("Waiting for the app, Collector and all three signals in Aspire…", flush=True)
        wait_until_ready()
        print(f"OurPanel: http://127.0.0.1:3000\nAspire Dashboard: http://127.0.0.1:{DASHBOARD}")


if __name__ == "__main__":
    try:
        main()
    except (OSError, subprocess.CalledProcessError) as error:
        sys.exit(f"{error}. Check rootless Podman, `mise install` and `mise run dev:logs`. "
                 "Use `mise run dev:down` to clean up.")
    except KeyboardInterrupt:
        sys.exit(130)
