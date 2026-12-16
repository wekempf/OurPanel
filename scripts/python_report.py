"""Run the complete Python suite once, retaining reports even on test failure."""
from pathlib import Path
import unittest

from coverage import Coverage
import xmlrunner


if __name__ == "__main__":
    output = Path("target/python-report")
    output.mkdir(exist_ok=True, parents=True)
    coverage = Coverage(source=["scripts"], omit=["*/tests/*"], data_file=str(output / ".coverage"))
    with coverage.collect():
        suite = unittest.defaultTestLoader.discover("scripts/tests")
        with (output / "python.xml").open("wb") as report:
            result = xmlrunner.XMLTestRunner(output=report, outsuffix="", verbosity=2).run(suite)
    coverage.lcov_report(outfile=str(output / "lcov.info"))
    coverage.html_report(directory=str(output / "html"))
    raise SystemExit(not result.wasSuccessful())
