use super::*;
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

    assert_eq!(
        result,
        Err(OutboundError::Upstream(Failure::ConnectionReset))
    );
    assert_eq!(attempts.len(), 2);
    assert!(
        attempts
            .iter()
            .all(|span| span.parent_span_id == operation.span_context.span_id())
    );
    assert!(
        operation
            .attributes
            .contains(&KeyValue::new("error.type", "transient"))
    );
    assert_eq!(
        transition.trace_context().unwrap().span_id,
        operation.span_context.span_id()
    );
    assert!(transition.attributes_iter().any(|(key,value)| key.as_str() == "breaker.state" && *value == AnyValue::from("open")));
}

#[tokio::test]
async fn resolved_release_event_reports_effective_state_in_the_startup_span() {
    use crate::application::release::Release;
    let capture = Capture::default();
    let telemetry = capture.telemetry();
    let decisions = ReleaseDecisions {
        application_shell: Release::Disabled,
    };

    telemetry
        .startup(async {
            telemetry.release_decisions(&Ok((Source::File, decisions)));
            Ok::<_, ()>(())
        })
        .await
        .unwrap();
    let records = capture.records();
    let event = &records[1];
    let fields: std::collections::HashMap<_, _> = event
        .attributes_iter()
        .map(|(key, value)| (key.as_str(), value.clone()))
        .collect();

    assert_eq!(event.event_name(), Some("ourpanel.release.resolved"));
    assert_eq!(
        event.trace_context().unwrap().span_id,
        records[0].trace_context().unwrap().span_id
    );
    assert_eq!(fields["release.provider"], AnyValue::from("toml"));
    assert_eq!(fields["release.source"], AnyValue::from("toggles.toml"));
    assert_eq!(fields["release.enabled_count"], AnyValue::Int(0));
    assert_eq!(fields["release.disabled_count"], AnyValue::Int(1));
    assert_eq!(
        fields["release.application_shell"],
        AnyValue::Boolean(false)
    );
}

#[test]
fn invalid_release_configuration_emits_a_safe_error() {
    let capture = Capture::default();
    let telemetry = capture.telemetry();

    telemetry.release_decisions(&Err(LoadError::UnknownToggle));
    let records = capture.records();

    assert_eq!(records[0].event_name(), Some("ourpanel.release.failed"));
    assert_eq!(records[0].severity_number(), Some(Severity::Error));
    assert_eq!(
        records[0].body(),
        Some(&AnyValue::from(
            "Release configuration failed: unknown release toggle in toggles.toml"
        ))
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

    assert_eq!(records.len(), 1);
    assert_eq!(records[0].event_name(), Some("ourpanel.operation.start"));
    assert!(spans.is_empty());
}

#[tokio::test]
async fn successful_startup_logs_share_the_span_identity_and_timestamps() {
    let capture = Capture::default();
    let telemetry = capture.telemetry();
    let success = ready(Ok::<_, ()>(()));

    telemetry.startup(success).await.unwrap();
    let spans = capture.finished_spans();
    let records = capture.records();

    assert_eq!(spans.len(), 1);
    let span = &spans[0];
    assert_eq!(span.name, "ourpanel.startup");
    assert_eq!(span.status, Status::Ok);
    assert_eq!(records.len(), 2);
    for record in &records {
        assert_eq!(
            record.trace_context().unwrap().span_id,
            span.span_context.span_id()
        );
    }
    assert_eq!(records[0].timestamp(), Some(span.start_time));
    assert_eq!(records[1].event_name(), Some("ourpanel.operation.end"));
    assert_eq!(records[1].timestamp(), Some(span.end_time));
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
    assert!(*seconds >= 0.0);
    assert_eq!(metric.name(), "ourpanel.operation.duration");
    assert_eq!(metric.unit(), "s");
    let AggregatedMetrics::F64(MetricData::Histogram(histogram)) = metric.data() else {
        panic!("expected a duration histogram")
    };
    let point = histogram.data_points().next().unwrap();
    assert_eq!(point.count(), 1);
    assert_eq!(point.sum(), *seconds);
    let labels = point.attributes().cloned().collect::<Vec<_>>();
    assert_eq!(labels.len(), 2);
    assert!(labels.contains(&KeyValue::new("operation", "ourpanel.startup")));
    assert!(labels.contains(&KeyValue::new("outcome", "success")));
}

#[tokio::test]
async fn startup_returns_private_errors_without_logging_them() {
    let capture = Capture::default();
    let telemetry = capture.telemetry();
    let private = format!("private-{}", Faker.fake::<u64>());
    let failure = Err::<(), _>(private.as_str());

    let result = telemetry.startup(ready(failure)).await;
    let records = capture.records();

    assert_eq!(result, failure);
    assert!(!format!("{records:?}").contains(&private));
}

#[tokio::test]
async fn failed_startup_marks_the_span_and_end_log_as_errors() {
    let capture = Capture::default();
    let telemetry = capture.telemetry();
    let failure = ready(Err::<(), _>(()));

    let result = telemetry.startup(failure).await;
    let spans = capture.finished_spans();
    let records = capture.records();

    assert!(result.is_err());
    assert_eq!(spans[0].status, Status::error("failure"));
    assert_eq!(spans[0].attributes, [KeyValue::new("outcome", "failure")]);
    assert_eq!(records[1].severity_number(), Some(Severity::Error));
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

    assert!(state.is_pending());
    assert!(active_during_poll);
    assert!(!active_between_polls);
    assert!(!active_after_drop);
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

    assert!(state.is_pending());
    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].status, Status::Unset);
    assert_eq!(spans[0].attributes, [KeyValue::new("outcome", "cancelled")]);
    assert_eq!(records.len(), 2);
    assert_eq!(records[1].severity_number(), Some(Severity::Warn));
    assert_eq!(
        records[1].trace_context().unwrap().span_id,
        spans[0].span_context.span_id()
    );
}

#[tokio::test]
async fn server_error_marks_the_request_failed_without_changing_the_response() {
    let capture = Capture::default();
    let telemetry = capture.telemetry();
    let request = ready(StatusCode::BAD_GATEWAY.into_response());

    let response = telemetry.http_request(Method::GET, None, request).await;
    let spans = capture.finished_spans();

    assert_eq!(response.status(), StatusCode::BAD_GATEWAY);
    assert_eq!(spans[0].status, Status::error("failure"));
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

    assert_eq!(before, after);
    assert_eq!(spans.len(), 2);
    assert_eq!(spans[0].name, "GET <unmatched>");
    assert_eq!(spans[0].parent_span_id, spans[1].span_context.span_id());
    assert_eq!(spans[0].status, Status::error("failure"));
    assert_eq!(spans[1].status, Status::Ok);
}
