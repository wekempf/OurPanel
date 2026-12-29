use super::*;
use crate::tests::assert_all;
use axum::{http::StatusCode, response::IntoResponse};
use fake::{Fake, Faker};
use opentelemetry::logs::AnyValue;
use opentelemetry_sdk::{
    logs::{InMemoryLogExporter, SdkLogRecord},
    metrics::{
        InMemoryMetricExporter,
        data::{AggregatedMetrics, MetricData},
    },
    trace::{InMemorySpanExporter, SpanData},
};
use std::{
    future::{pending, ready},
    task::{Context as TaskContext, Waker},
};
use test_that::prelude::*;

#[derive(Default)]
struct Capture {
    logs: InMemoryLogExporter,
    spans: InMemorySpanExporter,
    metrics: SdkMeterProvider,
}

impl Capture {
    fn telemetry(&self) -> Telemetry {
        Telemetry::from_providers(
            &SdkTracerProvider::builder()
                .with_simple_exporter(self.spans.clone())
                .build(),
            &SdkLoggerProvider::builder()
                .with_simple_exporter(self.logs.clone())
                .build(),
            &self.metrics,
        )
    }

    fn records(&self) -> Vec<SdkLogRecord> {
        self.logs
            .get_emitted_logs()
            .unwrap()
            .into_iter()
            .map(|log| log.record)
            .collect()
    }

    fn finished_spans(&self) -> Vec<SpanData> {
        self.spans.get_finished_spans().unwrap()
    }
}

#[test]
fn administrator_recovery_reports_only_the_event_without_request_data() {
    let capture = Capture::default();
    let telemetry = capture.telemetry();

    telemetry.recovery(RecoveryEvent::Redeemed);
    let records = capture.records();

    let [event] = records.as_slice() else {
        panic!("expected one recovery event")
    };
    assert_eq!(
        (
            event.event_name(),
            event.body(),
            event.attributes_iter().count()
        ),
        (Some("ourpanel.recovery.redeemed"), None, 0)
    );
}

#[test]
fn failed_renewal_reports_the_listener_and_safe_category() {
    let capture = Capture::default();
    let telemetry = capture.telemetry();

    telemetry.certificate(
        Role::Remote,
        CertificateEvent::Rejected(CertificateError::KeyMismatch),
    );
    let records = capture.records();

    let [record] = records.as_slice() else {
        panic!("expected one TLS event")
    };
    assert_eq!(
        (record.event_name(), record.severity_number(), record.body()),
        (
            Some("ourpanel.tls.reload_failed"),
            Some(Severity::Error),
            Some(&AnyValue::from(
                "OurPanel remote TLS: Rejected(KeyMismatch)"
            ))
        )
    );
}

#[tokio::test(start_paused = true)]
async fn failed_attempts_and_breaker_transition_belong_to_one_outbound_operation() {
    use crate::adapters::outbound::{Connection, Policy, Replay};
    let capture = Capture::default();
    let policy = Policy {
        attempts: 2,
        consecutive_failures: 1,
        ..Policy::default()
    };
    let connection = Connection::new(policy, capture.telemetry()).unwrap();

    let result = connection
        .run(Replay::ReadOnly, || {
            ready(Err::<(), _>(Failure::ConnectionReset))
        })
        .await;
    let spans = capture.finished_spans();
    let operation = spans
        .iter()
        .find(|span| span.name == "ourpanel.outbound.operation")
        .unwrap();
    let attempts: Vec<_> = spans
        .iter()
        .filter(|span| span.name == "ourpanel.outbound.attempt")
        .collect();
    let records = capture.records();
    let transition = records
        .iter()
        .find(|record| record.event_name() == Some("ourpanel.outbound.breaker"))
        .unwrap();

    let operation_id = operation.span_context.span_id();
    let parents: Vec<_> = attempts.iter().map(|span| span.parent_span_id).collect();
    let state = transition
        .attributes_iter()
        .find(|(key, _)| key.as_str() == "breaker.state")
        .map(|(_, value)| value.clone());

    assert_all(
        "two transient failures open the breaker on the same operation",
        [
            verify_that!(
                result,
                eq(Err(OutboundError::Upstream(Failure::ConnectionReset)))
            ),
            verify_that!(parents, eq(vec![operation_id; 2])),
            verify_that!(
                operation.attributes,
                contains(eq(KeyValue::new("error.type", "transient")))
            ),
            verify_that!(
                transition.trace_context().map(|trace| trace.span_id),
                eq(Some(operation_id))
            ),
            verify_that!(state, eq(Some(AnyValue::from("open")))),
        ],
    );
}

#[tokio::test]
async fn resolved_release_event_reports_effective_state_in_the_startup_span() {
    use crate::application::release::Release;
    let capture = Capture::default();
    let telemetry = capture.telemetry();
    let decisions = ReleaseDecisions {
        application_shell: Release::Disabled,
        weather: Release::Disabled,
        tasks: Release::Disabled,
        decorations: Release::Disabled,
        sleep: Release::Disabled,
        remote: Release::Disabled,
    };

    telemetry
        .startup(async {
            telemetry.release_decisions(&Ok((Source::File, decisions)));
            Ok::<_, ()>(())
        })
        .await
        .unwrap();
    let records = capture.records();
    let event = records
        .iter()
        .find(|record| record.event_name() == Some("ourpanel.release.resolved"))
        .expect("missing release event");
    let fields: std::collections::HashMap<_, _> = event
        .attributes_iter()
        .map(|(key, value)| (key.as_str(), value.clone()))
        .collect();

    let startup = records[0].trace_context().expect("missing startup context");

    assert_all(
        "startup reports the shell as disabled by the file",
        [
            verify_that!(
                event.trace_context().map(|trace| trace.span_id),
                eq(Some(startup.span_id))
            ),
            verify_that!(
                fields.get("release.provider"),
                eq(Some(&AnyValue::from("toml")))
            ),
            verify_that!(
                fields.get("release.source"),
                eq(Some(&AnyValue::from("toggles.toml")))
            ),
            verify_that!(
                fields.get("release.enabled_count"),
                eq(Some(&AnyValue::Int(0)))
            ),
            verify_that!(
                fields.get("release.disabled_count"),
                eq(Some(&AnyValue::Int(6)))
            ),
            verify_that!(
                fields.get("release.application_shell"),
                eq(Some(&AnyValue::Boolean(false)))
            ),
        ],
    );
}

#[test]
fn invalid_release_configuration_emits_a_safe_error() {
    let capture = Capture::default();
    let telemetry = capture.telemetry();

    telemetry.release_decisions(&Err(LoadError::UnknownToggle));
    let records = capture.records();

    let error = records.first().expect("missing release error");
    let expected =
        AnyValue::from("Release configuration failed: unknown release toggle in toggles.toml");

    assert_all(
        "an unknown toggle produces a safe error event",
        [
            verify_that!(error.event_name(), eq(Some("ourpanel.release.failed"))),
            verify_that!(error.severity_number(), eq(Some(Severity::Error))),
            verify_that!(error.body(), eq(Some(&expected))),
        ],
    );
}

#[tokio::test]
async fn startup_returns_the_work_result_unchanged() {
    let capture = Capture::default();
    let telemetry = capture.telemetry();
    let expected = Ok::<_, ()>(Faker.fake::<u64>());

    let result = telemetry.startup(ready(expected)).await;

    assert_eq!(result, expected);
}

#[tokio::test]
async fn startup_emits_only_the_start_event_before_work_completes() {
    let capture = Capture::default();
    let telemetry = capture.telemetry();
    let observe = async { Ok::<_, ()>((capture.records(), capture.finished_spans())) };

    let (records, spans) = telemetry.startup(observe).await.unwrap();

    let events: Vec<_> = records.iter().map(SdkLogRecord::event_name).collect();

    assert_all(
        "startup is still in progress",
        [
            verify_that!(events, eq(vec![Some("ourpanel.operation.start")])),
            verify_that!(spans.len(), eq(0)),
        ],
    );
}

#[tokio::test]
async fn successful_startup_finishes_one_successful_span() {
    let capture = Capture::default();
    let telemetry = capture.telemetry();

    telemetry.startup(ready(Ok::<_, ()>(()))).await.unwrap();
    let spans = capture.finished_spans();
    let outcomes: Vec<_> = spans
        .iter()
        .map(|span| (span.name.as_ref(), &span.status))
        .collect();

    assert_eq!(outcomes, [("ourpanel.startup", &Status::Ok)]);
}

#[tokio::test]
async fn successful_startup_logs_share_the_span_identity_and_timestamps() {
    let capture = Capture::default();
    let telemetry = capture.telemetry();
    let success = ready(Ok::<_, ()>(()));

    telemetry.startup(success).await.unwrap();
    let spans = capture.finished_spans();
    let records = capture.records();

    let span = spans.first().expect("missing startup span");
    let span_id = span.span_context.span_id();
    let events: Vec<_> = records
        .iter()
        .map(|record| {
            (
                record.event_name(),
                record.trace_context().map(|trace| trace.span_id),
                record.timestamp(),
            )
        })
        .collect();

    assert_eq!(
        events,
        [
            (
                Some("ourpanel.operation.start"),
                Some(span_id),
                Some(span.start_time)
            ),
            (
                Some("ourpanel.operation.end"),
                Some(span_id),
                Some(span.end_time)
            ),
        ]
    );
}

#[tokio::test]
async fn startup_histogram_records_the_logged_duration_in_seconds() {
    let metrics = InMemoryMetricExporter::default();
    let capture = Capture {
        metrics: SdkMeterProvider::builder()
            .with_periodic_exporter(metrics.clone())
            .build(),
        ..Capture::default()
    };
    let telemetry = capture.telemetry();
    let success = ready(Ok::<_, ()>(()));

    telemetry.startup(success).await.unwrap();
    capture.metrics.force_flush().unwrap();
    let batches = metrics.get_finished_metrics().unwrap();
    let records = capture.records();
    let elapsed = records[1]
        .attributes_iter()
        .find(|(key, _)| key.as_str() == "duration_s");
    let metric = batches[0]
        .scope_metrics()
        .flat_map(|scope| scope.metrics())
        .next()
        .unwrap();

    let Some((_, AnyValue::Double(seconds))) = elapsed else {
        panic!("missing duration_s")
    };
    let AggregatedMetrics::F64(MetricData::Histogram(histogram)) = metric.data() else {
        panic!("expected a duration histogram")
    };
    let point = histogram.data_points().next().unwrap();
    let labels = point.attributes().cloned().collect::<Vec<_>>();

    assert_all(
        "one successful startup contributes its logged duration in seconds",
        [
            verify_that!(metric.name(), eq("ourpanel.operation.duration")),
            verify_that!(metric.unit(), eq("s")),
            verify_that!(*seconds, ge(0.0)),
            verify_that!(point.count(), eq(1)),
            verify_that!(point.sum(), eq(*seconds)),
            verify_that!(
                labels,
                contains_exactly![
                    eq(KeyValue::new("operation", "ourpanel.startup")),
                    eq(KeyValue::new("outcome", "success"))
                ]
            ),
        ],
    );
}

#[tokio::test]
async fn startup_returns_the_original_error() {
    let capture = Capture::default();
    let telemetry = capture.telemetry();
    let failure = Err::<(), _>(Faker.fake::<u64>());

    let result = telemetry.startup(ready(failure)).await;

    assert_eq!(result, failure);
}

#[tokio::test]
async fn startup_omits_private_error_details_from_logs() {
    let capture = Capture::default();
    let telemetry = capture.telemetry();
    let private = format!("private-{}", Faker.fake::<u64>());
    let failure = Err::<(), _>(private.as_str());

    telemetry.startup(ready(failure)).await.unwrap_err();
    let records = capture.records();

    assert!(!format!("{records:?}").contains(&private));
}

#[tokio::test]
async fn failed_startup_marks_the_span_and_end_log_as_errors() {
    let capture = Capture::default();
    let telemetry = capture.telemetry();
    let failure = ready(Err::<(), _>(()));

    telemetry.startup(failure).await.unwrap_err();
    let spans = capture.finished_spans();
    let records = capture.records();

    let span = spans.first().expect("missing startup span");
    let end = records.get(1).expect("missing end event");

    assert_all(
        "the span and end event agree on failure",
        [
            verify_that!(span.status, eq(Status::error("failure"))),
            verify_that!(
                span.attributes,
                eq(vec![KeyValue::new("outcome", "failure")])
            ),
            verify_that!(end.severity_number(), eq(Some(Severity::Error))),
        ],
    );
}

#[test]
fn startup_context_is_active_only_while_polling() {
    let capture = Capture::default();
    let telemetry = capture.telemetry();
    let mut active_during_poll = false;
    let mut work = Box::pin(telemetry.startup(async {
        active_during_poll = Context::current().has_active_span();
        pending::<Result<(), ()>>().await
    }));
    let mut task = TaskContext::from_waker(Waker::noop());

    let state = work.as_mut().poll(&mut task);
    let active_between_polls = Context::current().has_active_span();
    drop(work);
    let active_after_drop = Context::current().has_active_span();

    assert_all(
        "context is scoped to the pending poll",
        [
            verify_that!(state.is_pending(), eq(true)),
            verify_that!(active_during_poll, eq(true)),
            verify_that!(active_between_polls, eq(false)),
            verify_that!(active_after_drop, eq(false)),
        ],
    );
}

#[test]
fn dropping_pending_startup_records_one_cancellation() {
    let capture = Capture::default();
    let telemetry = capture.telemetry();
    let mut work = Box::pin(telemetry.startup(pending::<Result<(), ()>>()));
    let mut task = TaskContext::from_waker(Waker::noop());
    let state = work.as_mut().poll(&mut task);

    drop(work);
    let spans = capture.finished_spans();
    let records = capture.records();

    let span = spans.first().expect("missing cancelled span");
    let end = records.get(1).expect("missing cancellation event");

    assert_all(
        "dropping pending work emits one cancellation warning",
        [
            verify_that!(state.is_pending(), eq(true)),
            verify_that!(spans.len(), eq(1)),
            verify_that!(span.status, eq(Status::Unset)),
            verify_that!(
                span.attributes,
                eq(vec![KeyValue::new("outcome", "cancelled")])
            ),
            verify_that!(records.len(), eq(2)),
            verify_that!(end.severity_number(), eq(Some(Severity::Warn))),
            verify_that!(
                end.trace_context().map(|trace| trace.span_id),
                eq(Some(span.span_context.span_id()))
            ),
        ],
    );
}

#[tokio::test]
async fn server_error_marks_the_request_failed() {
    let capture = Capture::default();
    let telemetry = capture.telemetry();
    let request = ready(StatusCode::BAD_GATEWAY.into_response());

    telemetry.http_request(Method::GET, None, request).await;
    let spans = capture.finished_spans();

    assert_eq!(spans[0].status, Status::error("failure"));
}

#[tokio::test]
async fn server_error_response_is_returned_unchanged() {
    let capture = Capture::default();
    let telemetry = capture.telemetry();
    let request = ready(StatusCode::BAD_GATEWAY.into_response());

    let response = telemetry.http_request(Method::GET, None, request).await;

    assert_eq!(response.status(), StatusCode::BAD_GATEWAY);
}

#[tokio::test]
async fn nested_server_error_preserves_parent_across_yield() {
    let capture = Capture::default();
    let telemetry = capture.telemetry();
    let request = ready(StatusCode::BAD_GATEWAY.into_response());
    let startup = async {
        let before = Context::current().span().span_context().span_id();
        tokio::task::yield_now().await;
        telemetry.http_request(Method::GET, None, request).await;
        let after = Context::current().span().span_context().span_id();
        Ok::<_, ()>((before, after))
    };

    let (before, after) = telemetry.startup(startup).await.unwrap();
    let spans = capture.finished_spans();

    let [child, parent] = spans.as_slice() else {
        panic!("expected child and parent spans, got {}", spans.len())
    };

    assert_all(
        "the failed request stays under its successful parent across a yield",
        [
            verify_that!(before, eq(parent.span_context.span_id())),
            verify_that!(after, eq(before)),
            verify_that!(child.name.as_ref(), eq("GET <unmatched>")),
            verify_that!(child.parent_span_id, eq(before)),
            verify_that!(child.status, eq(Status::error("failure"))),
            verify_that!(parent.status, eq(Status::Ok)),
        ],
    );
}
