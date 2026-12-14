//! Process-owned OTLP providers. Construct and shut down outside the async runtime.
use std::{env, sync::mpsc, thread, time::Duration};

use opentelemetry::KeyValue;
use opentelemetry_otlp::{
    LogExporter, MetricExporter, OTEL_EXPORTER_OTLP_ENDPOINT, OTEL_EXPORTER_OTLP_LOGS_ENDPOINT,
    OTEL_EXPORTER_OTLP_METRICS_ENDPOINT, OTEL_EXPORTER_OTLP_TRACES_ENDPOINT, Protocol, RetryPolicy,
    SpanExporter, WithExportConfig, WithHttpConfig,
};
use opentelemetry_sdk::{
    Resource,
    logs::{self, BatchLogProcessor, SdkLoggerProvider},
    metrics::{PeriodicReader, SdkMeterProvider},
    resource::{EnvResourceDetector, TelemetryResourceDetector},
    trace::{self, BatchSpanProcessor, SdkTracerProvider},
};
use reqwest::{Url, blocking::Client};

use super::Telemetry;

const QUEUE: usize = 512;
const BATCH: usize = 128;
const BATCH_INTERVAL: Duration = Duration::from_secs(1);
const ATTEMPT_TIMEOUT: Duration = Duration::from_millis(500);
const RETRY_BUDGET: Duration = Duration::from_millis(750);
const SHUTDOWN_LIMIT: Duration = Duration::from_secs(3);

#[derive(Debug, PartialEq, Eq)]
pub enum InitError {
    InvalidEndpoint(&'static str),
    HttpClient,
    TraceExporter,
    LogExporter,
    MetricExporter,
}

#[derive(Debug)]
pub enum ShutdownError {
    Worker(std::io::ErrorKind),
    Disconnected,
    Deadline,
    Traces,
    Logs,
    Metrics,
}

pub struct Export {
    traces: SdkTracerProvider,
    logs: SdkLoggerProvider,
    metrics: SdkMeterProvider,
}

fn validate_endpoint(key: &'static str, value: &str) -> Result<(), InitError> {
    let url = Url::parse(value).map_err(|_| InitError::InvalidEndpoint(key))?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.has_host()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(InitError::InvalidEndpoint(key));
    }
    Ok(())
}

fn http<B: WithExportConfig + WithHttpConfig>(builder: B, client: &Client) -> B {
    builder
        .with_protocol(Protocol::HttpBinary)
        .with_timeout(RETRY_BUDGET)
        .with_retry_policy(RetryPolicy::recommended().with_max_retries(1))
        .with_http_client(client.clone())
}

fn service_resource() -> Resource {
    let mut resource = Resource::builder_empty()
        .with_detector(Box::new(TelemetryResourceDetector))
        .with_service_name(env!("CARGO_PKG_NAME"))
        .with_attribute(KeyValue::new("service.version", env!("CARGO_PKG_VERSION")))
        .with_detector(Box::new(EnvResourceDetector::new()));
    if let Ok(name) = env::var("OTEL_SERVICE_NAME")
        && !name.trim().is_empty()
    {
        resource = resource.with_service_name(name);
    }
    resource.build()
}

impl Export {
    pub fn from_env() -> Result<Option<Self>, InitError> {
        if env::var("OTEL_SDK_DISABLED").is_ok_and(|value| value.eq_ignore_ascii_case("true"))
            || env::var_os(OTEL_EXPORTER_OTLP_ENDPOINT).is_none()
        {
            return Ok(None);
        }
        for name in [
            OTEL_EXPORTER_OTLP_ENDPOINT,
            OTEL_EXPORTER_OTLP_TRACES_ENDPOINT,
            OTEL_EXPORTER_OTLP_LOGS_ENDPOINT,
            OTEL_EXPORTER_OTLP_METRICS_ENDPOINT,
        ] {
            if let Some(value) = env::var_os(name) {
                validate_endpoint(
                    name,
                    value.to_str().ok_or(InitError::InvalidEndpoint(name))?,
                )?;
            }
        }
        let client = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .timeout(ATTEMPT_TIMEOUT)
            .build()
            .map_err(|_| InitError::HttpClient)?;
        let traces = http(SpanExporter::builder().with_http(), &client)
            .build()
            .map_err(|_| InitError::TraceExporter)?;
        let logs = http(LogExporter::builder().with_http(), &client)
            .build()
            .map_err(|_| InitError::LogExporter)?;
        let metrics = http(MetricExporter::builder().with_http(), &client)
            .build()
            .map_err(|_| InitError::MetricExporter)?;

        let resource = service_resource();
        let spans = BatchSpanProcessor::builder(traces)
            .with_batch_config(
                trace::BatchConfigBuilder::default()
                    .with_max_queue_size(QUEUE)
                    .with_max_export_batch_size(BATCH)
                    .with_scheduled_delay(BATCH_INTERVAL)
                    .build(),
            )
            .build();
        let records = BatchLogProcessor::builder(logs)
            .with_batch_config(
                logs::BatchConfigBuilder::default()
                    .with_max_queue_size(QUEUE)
                    .with_max_export_batch_size(BATCH)
                    .with_scheduled_delay(BATCH_INTERVAL)
                    .build(),
            )
            .build();
        let reader = PeriodicReader::builder(metrics)
            .with_interval(Duration::from_secs(15))
            .build();
        Ok(Some(Self {
            traces: SdkTracerProvider::builder()
                .with_resource(resource.clone())
                .with_span_processor(spans)
                .build(),
            logs: SdkLoggerProvider::builder()
                .with_resource(resource.clone())
                .with_log_processor(records)
                .build(),
            metrics: SdkMeterProvider::builder()
                .with_resource(resource)
                .with_reader(reader)
                .build(),
        }))
    }

    pub fn telemetry(&self) -> Telemetry {
        Telemetry::from_providers(&self.traces, &self.logs, &self.metrics)
    }

    pub fn shutdown(self) -> Result<(), ShutdownError> {
        // The SDK metric reader does not honor shutdown_with_timeout. Bound the whole
        // final drain independently so a stalled collector cannot hold the process open.
        let (done, finished) = mpsc::sync_channel(1);
        thread::Builder::new()
            .name("otel-shutdown".into())
            .spawn(move || {
                let traces = self.traces.shutdown_with_timeout(Duration::from_secs(1));
                let logs = self.logs.shutdown_with_timeout(Duration::from_secs(1));
                let metrics = self.metrics.shutdown();
                let _ = done.send(
                    traces
                        .map_err(|_| ShutdownError::Traces)
                        .and(logs.map_err(|_| ShutdownError::Logs))
                        .and(metrics.map_err(|_| ShutdownError::Metrics)),
                );
            })
            .map_err(|error| ShutdownError::Worker(error.kind()))?;
        finished
            .recv_timeout(SHUTDOWN_LIMIT)
            .map_err(|error| match error {
                mpsc::RecvTimeoutError::Timeout => ShutdownError::Deadline,
                mpsc::RecvTimeoutError::Disconnected => ShutdownError::Disconnected,
            })?
    }
}
