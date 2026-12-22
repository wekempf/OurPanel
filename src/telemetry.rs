//! Operation boundaries only. Never format raw request targets, payloads or errors.
use std::{
    sync::Arc,
    time::{Instant, SystemTime},
};

use crate::{
    adapters::{
        bootstrap::Role,
        outbound::{Error as OutboundError, Failure},
        release::{LoadError, PROVIDER, Source},
        server::CertificateError,
    },
    application::release::ReleaseDecisions,
};
use axum::{
    extract::MatchedPath,
    http::{Method, StatusCode},
    response::Response,
};
use opentelemetry::{
    Context, KeyValue,
    context::FutureExt,
    logs::{LogRecord, Logger, LoggerProvider, Severity},
    metrics::{Histogram, MeterProvider},
    trace::{SpanKind, Status, TraceContextExt, Tracer, TracerProvider},
};
use opentelemetry_sdk::{
    logs::{SdkLogRecord, SdkLogger, SdkLoggerProvider},
    metrics::SdkMeterProvider,
    trace::{SdkTracer, SdkTracerProvider},
};

#[derive(Clone, Default)]
pub struct Telemetry(Option<Arc<Signals>>);

struct Signals {
    tracer: SdkTracer,
    logger: SdkLogger,
    duration: Histogram<f64>,
}

enum Operation {
    Startup,
    Outbound,
    Attempt,
    HttpRequest {
        method: &'static str,
        route: Option<MatchedPath>,
    },
}

const METHOD: &str = "http.request.method";
const ROUTE: &str = "http.route";
const STATUS_CODE: &str = "http.response.status_code";

impl Operation {
    fn name(&self) -> &'static str {
        match self {
            Self::Startup => "ourpanel.startup",
            Self::Outbound => "ourpanel.outbound.operation",
            Self::Attempt => "ourpanel.outbound.attempt",
            Self::HttpRequest { .. } => "ourpanel.http.request",
        }
    }

    fn description(&self) -> String {
        match self {
            Self::Startup | Self::Outbound | Self::Attempt => self.name().into(),
            Self::HttpRequest { method, route } => {
                let template = route.as_ref().map_or("<unmatched>", MatchedPath::as_str);
                format!("{method} {template}")
            }
        }
    }

    fn annotate(&self, record: &mut SdkLogRecord) {
        record.add_attribute("operation", self.name());
        if let Self::HttpRequest { method, route } = self {
            record.add_attribute(METHOD, *method);
            if let Some(template) = route {
                record.add_attribute(ROUTE, template.as_str().to_owned());
            }
        }
    }
}

#[derive(Clone, Copy)]
enum Outcome {
    Success,
    Failure,
    Response(StatusCode),
    OutboundFailure(OutboundError),
    Cancelled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CertificateEvent {
    Warning,
    Urgent,
    Critical,
    Expired,
    Rejected(CertificateError),
    Renewed,
    Recovered,
}

#[derive(Clone, Copy)]
pub enum RecoveryEvent {
    Issued,
    Refused,
    Redeemed,
}

impl Telemetry {
    pub fn recovery(&self, event: RecoveryEvent) {
        let name = match event {
            RecoveryEvent::Issued => "ourpanel.recovery.issued",
            RecoveryEvent::Refused => "ourpanel.recovery.refused",
            RecoveryEvent::Redeemed => "ourpanel.recovery.redeemed",
        };
        eprintln!("{name}");
        if let Some(signals) = self.0.as_deref() {
            let mut record = signals.logger.create_log_record();
            record.set_timestamp(SystemTime::now());
            record.set_event_name(name);
            record.set_severity_number(Severity::Warn);
            signals.logger.emit(record);
        }
    }

    pub(crate) fn certificate(&self, role: Role, event: CertificateEvent) {
        let (name, severity) = match event {
            CertificateEvent::Warning => ("ourpanel.tls.warning", Severity::Warn),
            CertificateEvent::Urgent => ("ourpanel.tls.urgent", Severity::Warn),
            CertificateEvent::Critical => ("ourpanel.tls.critical", Severity::Error),
            CertificateEvent::Expired => ("ourpanel.tls.expired", Severity::Error),
            CertificateEvent::Rejected(_) => ("ourpanel.tls.reload_failed", Severity::Error),
            CertificateEvent::Renewed => ("ourpanel.tls.renewed", Severity::Info),
            CertificateEvent::Recovered => ("ourpanel.tls.recovered", Severity::Info),
        };
        let listener = match role {
            Role::Lan => "lan",
            Role::Remote => "remote",
        };
        let message = format!("OurPanel {listener} TLS: {event:?}");
        eprintln!("{message}");
        if let Some(signals) = self.0.as_deref() {
            let mut record = signals.logger.create_log_record();
            record.set_timestamp(SystemTime::now());
            record.set_event_name(name);
            record.set_severity_number(severity);
            record.add_attribute("listener", listener);
            record.set_body(message.into());
            signals.logger.emit(record);
        }
    }

    /// The caller owns provider lifetime and shutdown. Default telemetry is disabled.
    pub fn from_providers(
        traces: &SdkTracerProvider,
        logs: &SdkLoggerProvider,
        metrics: &SdkMeterProvider,
    ) -> Self {
        Self(Some(Arc::new(Signals {
            tracer: traces.tracer("ourpanel"),
            logger: logs.logger("ourpanel"),
            duration: metrics
                .meter("ourpanel")
                .f64_histogram("ourpanel.operation.duration")
                .with_unit("s")
                .build(),
        })))
    }

    pub fn release_decisions(&self, result: &Result<(Source, ReleaseDecisions), LoadError>) {
        let Some(signals) = self.0.as_deref() else {
            return;
        };
        let mut record = signals.logger.create_log_record();
        record.set_timestamp(SystemTime::now());
        record.add_attribute("release.provider", PROVIDER);
        match result {
            Ok((source, decisions)) => {
                let source = match source {
                    Source::ImplicitDefaults => "implicit_defaults",
                    Source::File => "toggles.toml",
                };
                let states = decisions.states();
                let enabled = states.iter().filter(|(_, on)| *on).count();
                let disabled = states.len() - enabled;
                record.set_event_name("ourpanel.release.resolved");
                record.set_severity_number(Severity::Info);
                record.add_attribute("release.source", source);
                record.add_attribute("release.enabled_count", enabled as i64);
                record.add_attribute("release.disabled_count", disabled as i64);
                for (key, state) in states {
                    record.add_attribute(format!("release.{key}"), state);
                }
                record.set_body(
                    format!(
                        "Release toggles from {source}: {enabled} enabled, {disabled} disabled"
                    )
                    .into(),
                );
            }
            Err(error) => {
                record.set_event_name("ourpanel.release.failed");
                record.set_severity_number(Severity::Error);
                record.set_body(format!("Release configuration failed: {error}").into());
            }
        }
        signals.logger.emit(record);
    }

    pub async fn startup<T, E>(&self, work: impl Future<Output = Result<T, E>>) -> Result<T, E> {
        self.observe(Operation::Startup, work, |result| {
            if result.is_err() {
                Outcome::Failure
            } else {
                Outcome::Success
            }
        })
        .await
    }

    pub(crate) async fn outbound<T>(
        &self,
        work: impl Future<Output = Result<T, OutboundError>>,
    ) -> Result<T, OutboundError> {
        self.observe(Operation::Outbound, work, |result| match result {
            Ok(_) => Outcome::Success,
            Err(error) => Outcome::OutboundFailure(*error),
        })
        .await
    }

    pub(crate) async fn outbound_attempt<T>(
        &self,
        work: impl Future<Output = Result<T, Failure>>,
    ) -> Result<T, Failure> {
        self.observe(Operation::Attempt, work, |result| match result {
            Ok(_) => Outcome::Success,
            Err(failure) => Outcome::OutboundFailure(OutboundError::Upstream(*failure)),
        })
        .await
    }

    pub(crate) fn breaker_transition(&self, state: tower_resilience_circuitbreaker::CircuitState) {
        use tower_resilience_circuitbreaker::CircuitState;
        let Some(signals) = self.0.as_deref() else {
            return;
        };
        let state = match state {
            CircuitState::Closed => "closed",
            CircuitState::Open => "open",
            CircuitState::HalfOpen => "half_open",
        };
        let mut record = signals.logger.create_log_record();
        record.set_timestamp(SystemTime::now());
        record.set_event_name("ourpanel.outbound.breaker");
        record.set_severity_number(Severity::Info);
        record.add_attribute("breaker.state", state);
        record.set_body(format!("Outbound circuit: {state}").into());
        signals.logger.emit(record);
    }

    pub(crate) async fn http_request(
        &self,
        method: Method,
        route: Option<MatchedPath>,
        work: impl Future<Output = Response>,
    ) -> Response {
        let method = match method {
            Method::GET => "GET",
            Method::HEAD => "HEAD",
            Method::POST => "POST",
            Method::PUT => "PUT",
            Method::PATCH => "PATCH",
            Method::DELETE => "DELETE",
            Method::OPTIONS => "OPTIONS",
            Method::CONNECT => "CONNECT",
            Method::TRACE => "TRACE",
            _ => "_OTHER",
        };
        self.observe(Operation::HttpRequest { method, route }, work, |response| {
            Outcome::Response(response.status())
        })
        .await
    }

    async fn observe<T>(
        &self,
        operation: Operation,
        work: impl Future<Output = T>,
        classify: impl FnOnce(&T) -> Outcome,
    ) -> T {
        let Some(signals) = self.0.as_deref() else {
            return work.await;
        };
        let start = SystemTime::now();
        let clock = Instant::now();
        let description = operation.description();
        let mut builder = signals
            .tracer
            .span_builder(description.clone())
            .with_start_time(start);
        if let Operation::HttpRequest { method, route } = &operation {
            let mut attributes = vec![KeyValue::new(METHOD, *method)];
            if let Some(template) = route {
                attributes.push(KeyValue::new(ROUTE, template.as_str().to_owned()));
            }
            builder = builder
                .with_kind(SpanKind::Server)
                .with_attributes(attributes);
        }
        let span = builder.start(&signals.tracer);
        let context = Context::current_with_span(span);
        let mut scope = Scope {
            signals,
            operation,
            description,
            clock,
            context: context.clone(),
            outcome: Outcome::Cancelled,
        };
        {
            let _entered = context.clone().attach();
            let mut record = signals.logger.create_log_record();
            record.set_event_name("ourpanel.operation.start");
            record.set_body(format!("{} started", scope.description).into());
            record.set_timestamp(start);
            record.set_severity_number(Severity::Info);
            scope.operation.annotate(&mut record);
            signals.logger.emit(record);
        }
        let result = work.with_context(context).await;
        scope.outcome = classify(&result);
        result
    }
}

// A polled future dropped before completion is cancelled, never implicitly successful.
struct Scope<'a> {
    signals: &'a Signals,
    operation: Operation,
    description: String,
    clock: Instant,
    context: Context,
    outcome: Outcome,
}

impl Drop for Scope<'_> {
    fn drop(&mut self) {
        let elapsed = self.clock.elapsed().as_secs_f64();
        let end = SystemTime::now();
        let _entered = self.context.clone().attach();
        let (outcome, severity, status) = match self.outcome {
            Outcome::Response(code) if code.is_server_error() => {
                ("failure", Severity::Error, Status::error("failure"))
            }
            Outcome::Success | Outcome::Response(_) => ("success", Severity::Info, Status::Ok),
            Outcome::Failure | Outcome::OutboundFailure(_) => {
                ("failure", Severity::Error, Status::error("failure"))
            }
            Outcome::Cancelled => ("cancelled", Severity::Warn, Status::Unset),
        };
        let name = self.operation.name();
        let label = KeyValue::new("outcome", outcome);
        let span = self.context.span();
        span.set_attribute(label.clone());
        span.set_status(status);
        let mut record = self.signals.logger.create_log_record();
        record.set_event_name("ourpanel.operation.end");
        let description = &self.description;
        let message = match self.outcome {
            Outcome::Response(code) => {
                let number = i64::from(code.as_u16());
                span.set_attribute(KeyValue::new(STATUS_CODE, number));
                record.add_attribute(STATUS_CODE, number);
                format!("{description} → {code} ({elapsed:.6} s)")
            }
            Outcome::OutboundFailure(error) => {
                let reason = match error {
                    OutboundError::CapacityTimeout => "capacity_timeout",
                    OutboundError::Deadline => "deadline",
                    OutboundError::CircuitOpen => "circuit_open",
                    OutboundError::Upstream(Failure::Timeout) => "attempt_timeout",
                    OutboundError::Upstream(failure) if failure.transient() => "transient",
                    OutboundError::Upstream(_) => "terminal",
                };
                span.set_attribute(KeyValue::new("error.type", reason));
                record.add_attribute("error.type", reason);
                format!("{description} failed: {reason} ({elapsed:.6} s)")
            }
            _ => format!("{description} ended: {outcome} ({elapsed:.6} s)"),
        };
        record.set_body(message.into());
        record.set_timestamp(end);
        record.set_severity_number(severity);
        self.operation.annotate(&mut record);
        record.add_attribute("outcome", outcome);
        record.add_attribute("duration_s", elapsed);
        self.signals.logger.emit(record);
        self.signals
            .duration
            .record(elapsed, &[KeyValue::new("operation", name), label]);
        span.end_with_timestamp(end);
    }
}

pub mod export;

#[cfg(test)]
mod tests;
