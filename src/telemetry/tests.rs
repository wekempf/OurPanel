use super::*;
use axum::{http::StatusCode, response::IntoResponse};
use opentelemetry::logs::AnyValue;
use opentelemetry_sdk::{
    logs::InMemoryLogExporter,
    metrics::{
        InMemoryMetricExporter,
        data::{AggregatedMetrics, MetricData},
    },
    trace::InMemorySpanExporter,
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
}

#[tokio::test]
async fn startup_logs_match_span_times_and_histogram() {
    let metrics = InMemoryMetricExporter::default();
    let capture = Capture {
        metrics: SdkMeterProvider::builder()
            .with_periodic_exporter(metrics.clone())
            .build(),
        ..Capture::default()
    };
    let telemetry = capture.telemetry();
    let result = telemetry
        .startup(async {
            assert_eq!(capture.logs.get_emitted_logs().unwrap().len(), 1);
            assert!(capture.spans.get_finished_spans().unwrap().is_empty());
            Ok::<_, ()>(42)
        })
        .await;
    assert_eq!(result, Ok(42));
    let spans = capture.spans.get_finished_spans().unwrap();
    assert_eq!(spans.len(), 1);
    let span = &spans[0];
    assert_eq!(span.name, "ourpanel.startup");
    assert_eq!(span.status, Status::Ok);
    let logs = capture.logs.get_emitted_logs().unwrap();
    assert_eq!(logs.len(), 2);
    for log in &logs {
        assert_eq!(
            log.record.trace_context().unwrap().span_id,
            span.span_context.span_id()
        );
    }
    assert_eq!(
        logs[0].record.event_name(),
        Some("ourpanel.operation.start")
    );
    assert_eq!(logs[0].record.timestamp(), Some(span.start_time));
    let end = &logs[1].record;
    assert_eq!(end.event_name(), Some("ourpanel.operation.end"));
    assert_eq!(end.timestamp(), Some(span.end_time));
    let (_, AnyValue::Double(duration)) = end
        .attributes_iter()
        .find(|(k, _)| k.as_str() == "duration_s")
        .unwrap()
    else {
        panic!("expected duration in seconds")
    };
    assert!(*duration >= 0.0);
    capture.metrics.force_flush().unwrap();
    let batches = metrics.get_finished_metrics().unwrap();
    let metric = batches[0]
        .scope_metrics()
        .next()
        .unwrap()
        .metrics()
        .next()
        .unwrap();
    assert_eq!(metric.name(), "ourpanel.operation.duration");
    assert_eq!(metric.unit(), "s");
    let AggregatedMetrics::F64(MetricData::Histogram(histogram)) = metric.data() else {
        panic!("expected a duration histogram")
    };
    let point = histogram.data_points().next().unwrap();
    assert_eq!(point.count(), 1);
    assert_eq!(point.sum(), *duration);
    assert_eq!(
        point.attributes().cloned().collect::<Vec<_>>(),
        [
            KeyValue::new("operation", "ourpanel.startup"),
            KeyValue::new("outcome", "success")
        ]
    );
}

#[tokio::test]
async fn failure_preserves_error_without_recording_it() {
    let capture = Capture::default();
    let telemetry = capture.telemetry();
    let error = Err::<(), _>("synthetic-private-value");
    assert_eq!(telemetry.startup(async { error }).await, error);
    let spans = capture.spans.get_finished_spans().unwrap();
    assert_eq!(spans[0].status, Status::error("failure"));
    assert_eq!(spans[0].attributes, [KeyValue::new("outcome", "failure")]);
    let logs = capture.logs.get_emitted_logs().unwrap();
    assert_eq!(logs[1].record.severity_number(), Some(Severity::Error));
    assert!(!format!("{logs:?}").contains("synthetic-private-value"));
}

#[tokio::test]
async fn context_is_scoped_to_each_poll_and_cancelled_work_ends_once() {
    let capture = Capture::default();
    let telemetry = capture.telemetry();
    let mut pending = Box::pin(telemetry.startup(async {
        assert!(Context::current().has_active_span());
        std::future::pending::<Result<(), ()>>().await
    }));
    tokio::select! {
        biased;
        _ = &mut pending => panic!("unexpected completion"),
        _ = std::future::ready(()) => {}
    }
    assert!(!Context::current().has_active_span());
    drop(pending);
    assert!(!Context::current().has_active_span());
    let spans = capture.spans.get_finished_spans().unwrap();
    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].status, Status::Unset);
    assert_eq!(spans[0].attributes, [KeyValue::new("outcome", "cancelled")]);
    let logs = capture.logs.get_emitted_logs().unwrap();
    assert_eq!(logs.len(), 2);
    assert_eq!(logs[1].record.severity_number(), Some(Severity::Warn));
    assert_eq!(
        logs[1].record.trace_context().unwrap().span_id,
        spans[0].span_context.span_id()
    );
}

#[tokio::test]
async fn nested_server_error_keeps_parent_across_yield() {
    let capture = Capture::default();
    let telemetry = capture.telemetry();
    telemetry
        .startup(async {
            let parent = Context::current().span().span_context().span_id();
            tokio::task::yield_now().await;
            let response = telemetry
                .http_request(async { StatusCode::BAD_GATEWAY.into_response() })
                .await;
            assert_eq!(response.status(), StatusCode::BAD_GATEWAY);
            assert_eq!(Context::current().span().span_context().span_id(), parent);
            Ok::<_, ()>(())
        })
        .await
        .unwrap();
    let spans = capture.spans.get_finished_spans().unwrap();
    assert_eq!(spans.len(), 2);
    assert_eq!(spans[0].name, "ourpanel.http.request");
    assert_eq!(spans[0].parent_span_id, spans[1].span_context.span_id());
    assert_eq!(spans[0].status, Status::error("failure"));
    assert_eq!(spans[1].status, Status::Ok);
}
