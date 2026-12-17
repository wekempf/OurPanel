import io
from pathlib import Path
from secrets import token_hex
import sys
import tempfile
import unittest
from xml.etree import ElementTree

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import review


class TestResults(unittest.TestCase):
    def test_node_cases_are_wrapped_for_codecov_without_duplicating_nested_cases(self):
        document = ElementTree.ElementTree(ElementTree.fromstring('''<testsuites>
            <testcase name="direct"><skipped/></testcase>
            <testsuite><testcase name="nested"/></testsuite>
        </testsuites>'''))

        output = io.BytesIO()

        review.write_analytics([document], output)
        combined = ElementTree.fromstring(output.getvalue())

        direct = combined.findall('testcase')
        nested = sorted(case.get('name') for case in combined.findall('testsuite/testcase'))

        self.assertEqual({'direct': direct, 'nested': nested},
                         {'direct': [], 'nested': ['direct', 'nested']})

    def test_analytics_expands_skipped_tags_for_codecov(self):
        document = ElementTree.fromstring('<testsuites><testcase><skipped/></testcase></testsuites>')
        output = io.BytesIO()

        review.write_analytics([document], output)

        self.assertIn(b'<skipped></skipped>', output.getvalue())

    def test_direct_node_case_and_nested_suite_have_individual_durations(self):
        document = ElementTree.fromstring('''<testsuites>
            <testcase name="direct" time="0.000003"/>
            <testsuite><testcase name="nested" time="1.2"/></testsuite>
        </testsuites>''')

        results = list(review.cases(token_hex(), document))

        self.assertEqual([(case.name, case.seconds) for case in results],
                         [("direct", 0.000003), ("nested", 1.2)])

    def test_failure_error_and_skip_preserve_diagnostics(self):
        for tag, expected in (("failure", "failed"), ("error", "failed"), ("skipped", "skipped")):
            with self.subTest(tag=tag):
                reason = token_hex()
                document = ElementTree.fromstring(
                    f'<testcase name="{token_hex()}"><{tag} message="{reason}"/></testcase>')

                case, = review.cases(token_hex(), document)

                self.assertEqual((case.outcome, case.reason), (expected, reason))

    def test_malformed_timing_cannot_enter_comment_json(self):
        document = ElementTree.fromstring(f'<testcase name="{token_hex()}" time="NaN"/>')

        with self.assertRaises(ValueError):
            list(review.cases(token_hex(), document))

    def test_missing_reports_are_explicit_and_never_counted_as_passes(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            output = io.StringIO()
            (root / 'web').mkdir()
            (root / 'web/web.xml').write_text('''<testsuites>
                <testcase name="fast" time="0.001"/>
                <testcase name="slow" time="1"><failure message="broken"/></testcase>
                <testcase name="ignored"><skipped/></testcase>
            </testsuites>''')

            summary = review.summarize(root, output)

            self.assertEqual({key: summary[key] for key in ('incomplete', 'suites')},
                             {'incomplete': True, 'suites': {'Frontend': [1, 1, 1, 1.001]}})

    def test_missing_report_is_named_in_the_summary(self):
        with tempfile.TemporaryDirectory() as directory:
            output = io.StringIO()

            review.summarize(Path(directory), output)

            self.assertIn('rust/rust.xml', output.getvalue())

    def test_slowest_list_orders_executed_cases_and_omits_skips(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / 'web').mkdir()
            (root / 'web/web.xml').write_text('''<testsuites>
                <testcase name="fast" time="0.001"/>
                <testcase name="slow" time="1"><failure/></testcase>
                <testcase name="ignored" time="2"><skipped/></testcase>
            </testsuites>''')

            summary = review.summarize(root, io.StringIO())

            self.assertEqual(summary['slow'], [['Frontend', 'slow', 1], ['Frontend', 'fast', 0.001]])

    def test_summary_includes_failure_reason(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            output = io.StringIO()
            reason = token_hex()
            (root / 'web').mkdir()
            (root / 'web/web.xml').write_text(
                f'<testsuites><testcase name="{token_hex()}"><failure message="{reason}"/></testcase></testsuites>')

            review.summarize(root, output)

            self.assertIn(reason, output.getvalue())

    def test_summary_includes_files_with_no_coverage(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            output = io.StringIO()
            (root / 'web').mkdir()
            (root / 'web/lcov.info').write_text(f'SF:{token_hex()}.ts\nLF:90\nLH:0\nend_of_record\n')

            review.summarize(root, output)

            self.assertIn('0/90', output.getvalue())

    def test_acceptance_timings_are_separate_from_unit_timings(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            output = io.StringIO()
            (root / 'acceptance').mkdir()
            (root / 'acceptance/acceptance.xml').write_text('''<testsuites><testsuite name="Dashboard">
                <testcase name="Open Today" time="1.25"/>
            </testsuite></testsuites>''')

            summary = review.summarize(root, output)

            self.assertEqual({key: summary[key] for key in ('suites', 'scenarios', 'slow')}, {
                'suites': {'Acceptance': [1, 0, 0, 1.25]},
                'scenarios': [['Acceptance', 'Open Today', 1.25]],
                'slow': [],
            })

    def test_acceptance_does_not_require_browser_coverage(self):
        with tempfile.TemporaryDirectory() as directory:
            output = io.StringIO()

            review.summarize(Path(directory), output)

            self.assertNotIn('acceptance/lcov.info', output.getvalue())

    def test_acceptance_scenario_appears_once_in_analytics(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / 'acceptance').mkdir()
            (root / 'acceptance/acceptance.xml').write_text('''<testsuites><testsuite name="Dashboard">
                <testcase name="Open Today" time="1.25"/>
            </testsuite></testsuites>''')

            review.summarize(root, io.StringIO())
            analytics = ElementTree.parse(root / 'analytics.xml')

            self.assertEqual([case.get('name') for case in analytics.iter('testcase')], ['Open Today'])

    def test_lcov_rejects_partial_record_instead_of_reporting_zero(self):
        lines = [f'SF:{token_hex()}', 'LH:0', 'end_of_record']

        with self.assertRaises(ValueError):
            list(review.line_counts(lines))
