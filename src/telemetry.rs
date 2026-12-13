//! Operation boundaries only. Inputs, responses and errors are never formatted here.
use std::{
    sync::Arc,
    time::{Instant, SystemTime},
};

use axum::response::Response;
use opentelemetry::{
    Context, KeyValue,
    context::FutureExt,
    logs::{LogRecord, Logger, LoggerProvider, Severity},
    metrics::{Histogram, MeterProvider},
    trace::{Status, TraceContextExt, Tracer, TracerProvider},
};
use opentelemetry_sdk::{
    logs::{SdkLogger, SdkLoggerProvider},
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

#[derive(Clone, Copy)]
enum Operation {
    Startup,
    HttpRequest,
}

impl Operation {
    fn name(self) -> &'static str {
        match self {
            Self::Startup => "ourpanel.startup",
            Self::HttpRequest => "ourpanel.http.request",
        }
    }
}

#[derive(Clone, Copy)]
enum Outcome {
    Success,
    Failure,
    Cancelled,
}

impl Telemetry {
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

    pub async fn startup<T, E>(&self, work: impl Future<Output = Result<T, E>>) -> Result<T, E> {
        self.observe(Operation::Startup, work, Result::is_err).await
    }

    pub(crate) async fn http_request(&self, work: impl Future<Output = Response>) -> Response {
        self.observe(Operation::HttpRequest, work, |response| {
            response.status().is_server_error()
        })
        .await
    }

    async fn observe<T>(
        &self,
        operation: Operation,
        work: impl Future<Output = T>,
        failed: impl FnOnce(&T) -> bool,
    ) -> T {
        let Some(signals) = self.0.as_deref() else {
            return work.await;
        };
        let start = SystemTime::now();
        let clock = Instant::now();
        let span = signals
            .tracer
            .span_builder(operation.name())
            .with_start_time(start)
            .start(&signals.tracer);
        let context = Context::current_with_span(span);
        let mut scope = Scope {
            signals,
            operation,
            clock,
            context: context.clone(),
            outcome: Outcome::Cancelled,
        };
        {
            let _entered = context.clone().attach();
            let mut record = signals.logger.create_log_record();
            record.set_event_name("ourpanel.operation.start");
            record.set_timestamp(start);
            record.set_severity_number(Severity::Info);
            record.add_attribute("operation", operation.name());
            signals.logger.emit(record);
        }
        let result = work.with_context(context).await;
        scope.outcome = if failed(&result) {
            Outcome::Failure
        } else {
            Outcome::Success
        };
        result
    }
}

// A polled future dropped before completion is cancelled, never implicitly successful.
struct Scope<'a> {
    signals: &'a Signals,
    operation: Operation,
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
            Outcome::Success => ("success", Severity::Info, Status::Ok),
            Outcome::Failure => ("failure", Severity::Error, Status::error("failure")),
            Outcome::Cancelled => ("cancelled", Severity::Warn, Status::Unset),
        };
        let name = self.operation.name();
        let label = KeyValue::new("outcome", outcome);
        let span = self.context.span();
        span.set_attribute(label.clone());
        span.set_status(status);
        let mut record = self.signals.logger.create_log_record();
        record.set_event_name("ourpanel.operation.end");
        record.set_timestamp(end);
        record.set_severity_number(severity);
        record.add_attribute("operation", name);
        record.add_attribute("outcome", outcome);
        record.add_attribute("duration_s", elapsed);
        self.signals.logger.emit(record);
        self.signals
            .duration
            .record(elapsed, &[KeyValue::new("operation", name), label]);
        span.end_with_timestamp(end);
    }
}

#[cfg(test)]
mod tests;
