use test_that::TestResult;

/// Report every mismatch for one behavior, without catching unrelated panics.
#[track_caller]
pub(crate) fn assert_all(label: &str, checks: impl IntoIterator<Item = TestResult<()>>) {
    let failures: Vec<_> = checks
        .into_iter()
        .filter_map(Result::err)
        .map(|failure| failure.to_string())
        .collect();

    assert!(
        failures.is_empty(),
        "{label} ({} failed)\n{}",
        failures.len(),
        failures.join("\n")
    );
}
