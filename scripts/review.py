"""Summarize canonical JUnit runs and available LCOV artifacts."""
from collections import Counter
from dataclasses import dataclass
import json
import math
import os
from pathlib import Path
import re
import sys
from xml.etree import ElementTree


@dataclass(frozen=True)
class Case:
    suite: str
    name: str
    seconds: float
    outcome: str
    reason: str


def cases(suite, report):
    for case in report.iter("testcase"):
        seconds = float(case.get("time", 0))
        if not math.isfinite(seconds) or seconds < 0:
            raise ValueError("Invalid test duration")
        name = "::".join(filter(None, (case.get("classname"), case.attrib["name"])))
        for tag, outcome in (("failure", "failed"), ("error", "failed"), ("skipped", "skipped")):
            problem = case.find(tag)
            if problem is not None:
                reason = problem.get("message") or problem.text or problem.get("type") or tag
                yield Case(suite, name, seconds, outcome, reason)
                break
        else:
            yield Case(suite, name, seconds, "passed", "")


def line_counts(lines):
    source = None
    for line in lines:
        field, _, value = line.strip().partition(":")
        if field == "SF":
            source = Path(value)
            if source.is_absolute():
                source = source.relative_to(Path.cwd())
            total = hit = None
        elif field == "LF":
            total = int(value)
        elif field == "LH":
            hit = int(value)
        elif field == "end_of_record":
            if source is None or hit is None or total is None or not 0 <= hit <= total:
                raise ValueError("Invalid LCOV record")
            yield str(source), hit, total
            source = None
    if source is not None:
        raise ValueError("Incomplete LCOV record")


def label(text):
    return re.sub(r"[^\w .:/+()-]", " ", " ".join(text.split())[:180])


def write_analytics(suites, path):
    # Codecov CLI 11.3.2's parser treats a self-closing <skipped/> as a pass.
    combined = ElementTree.Element("testsuites")
    for document in suites:
        combined.extend(document.findall("testsuite"))
        # Node emits direct cases, but the parser requires a parent suite.
        direct = document.findall("testcase")
        if direct:
            suite = ElementTree.SubElement(combined, "testsuite", name="Node", tests=str(len(direct)))
            suite.extend(direct)
    ElementTree.ElementTree(combined).write(path, encoding="utf-8", xml_declaration=True,
                                           short_empty_elements=False)


def summarize(reports, output):
    missing = []
    all_cases = []
    suites = []
    counts = {}
    files = []
    for suite, tests, coverage in (
        ("Rust", "rust/rust.xml", "coverage/lcov.info"),
        ("Python", "python/python.xml", "python/lcov.info"),
        ("Frontend", "web/web.xml", "web/lcov.info"),
        ("Acceptance", "acceptance/acceptance.xml", None),
    ):
        path = reports / tests
        results = []
        if path.is_file():
            document = ElementTree.parse(path)
            results = list(cases(suite, document))
            suites.append(document)
        if results:
            all_cases.extend(results)
            outcomes = Counter(case.outcome for case in results)
            counts[suite] = [outcomes[key] for key in ("passed", "failed", "skipped")] + [
                round(sum(case.seconds for case in results), 6)
            ]
        else:
            missing.append(tests)
        if coverage is None:
            continue
        path = reports / coverage
        records = list(line_counts(path.read_text().splitlines())) if path.is_file() else []
        if not records:
            missing.append(coverage)
        files.extend((suite, *record) for record in records)

    if suites:
        write_analytics(suites, reports / "analytics.xml")
    print("## Test results\n", file=output)
    if missing:
        print("**Incomplete reports:**", ", ".join(missing), "\n", file=output)
    print("Suite | Passed | Failed | Skipped | Summed test time\n---|---:|---:|---:|---:", file=output)
    for suite, (passed, failed, skipped, duration) in counts.items():
        print(f"{suite} | {passed} | {failed} | {skipped} | {duration:.3f}s", file=output)
    print("\nParallel test times are added, not wall-clock durations.", file=output)
    slow = sorted((case for case in all_cases if case.outcome != "skipped"),
                  key=lambda case: case.seconds, reverse=True)[:5]
    print("\n### Slowest tests\n", file=output)
    for case in slow:
        print(f"- {case.seconds:.3f}s · {case.suite} · `{label(case.name)}`", file=output)
    problems = [case for case in all_cases if case.outcome != "passed"]
    if problems:
        print("\n### Failed or skipped\n", file=output)
        for case in problems[:50]:
            print(f"- {case.suite} · `{label(case.name)}` · {case.outcome}: `{label(case.reason)}`", file=output)
    print("\n### Line coverage (most missed lines first)\n", file=output)
    print("Suite | Source | Covered | Missed | Coverage\n---|---|---:|---:|---:", file=output)
    for suite, name, hit, total in sorted(files, key=lambda item: item[2] - item[3]):
        percent = f"{hit / total:.2%}" if total else "—"
        print(f"{suite} | `{label(name)}` | {hit}/{total} | {total - hit} | {percent}", file=output)
    hit = sum(row[2] for row in files)
    total = sum(row[3] for row in files)
    if total:
        print(f"**Reported** | All | {hit}/{total} | {total - hit} | {hit / total:.2%}", file=output)
    print("\n<details><summary>Individual results (first 1,000; full JUnit in artifacts)</summary>\n", file=output)
    for case in all_cases[:1000]:
        print(f"- {case.suite} · `{label(case.name)}` · {case.outcome} · {case.seconds:.6f}s", file=output)
    print("\n</details>", file=output)
    # The default-branch publisher must still understand reports from the PR introducing acceptance.
    return {"suites": counts, "incomplete": bool(missing),
            "slow": [[case.suite, label(case.name), case.seconds] for case in slow if case.suite != "Acceptance"],
            "scenarios": [[case.suite, label(case.name), case.seconds] for case in slow if case.suite == "Acceptance"]}


if __name__ == "__main__":
    reports = Path(sys.argv[1])
    with Path(os.environ["GITHUB_STEP_SUMMARY"]).open("a") as output:
        review = summarize(reports, output)
    (reports / "review.json").write_text(json.dumps(review))
    raise SystemExit(review["incomplete"])
