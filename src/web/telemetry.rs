//! Logs and metrics of `loxli web` over OTLP, next to the traces of
//! [`super::trace`]. The standard `OTEL_*` variables set them up; without an
//! endpoint nothing is sent and `loxli web` prints what it always printed.
//!
//! `OTEL_LOGS_EXPORTER=none` or `OTEL_METRICS_EXPORTER=none` turns one off
//! (Phoenix takes traces only). Metrics are cumulative, as the SDK sends them.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};

use anyhow::{Context as _, Result};
use axum::extract::{MatchedPath, Request, State};
use axum::middleware::Next;
use axum::response::Response;
use opentelemetry::logs::{AnyValue, LogRecord as _, Logger as _, LoggerProvider as _, Severity};
use opentelemetry::metrics::{Counter, Histogram};
use opentelemetry::{Key, KeyValue};
use opentelemetry_otlp::{Protocol, WithExportConfig};
use opentelemetry_sdk::Resource;
use opentelemetry_sdk::logs::{SdkLogger, SdkLoggerProvider};
use opentelemetry_sdk::metrics::SdkMeterProvider;

use super::S;

const LAST_EXPORT: Duration = Duration::from_secs(5);

/// Whether a signal goes out: an endpoint is set and nothing turns it off.
pub fn wanted(signal: &str) -> bool {
    let var = |k: &str| std::env::var(k).ok().filter(|v| !v.trim().is_empty());
    let off = var("OTEL_SDK_DISABLED").is_some_and(|v| v.eq_ignore_ascii_case("true"))
        || var(&format!("OTEL_{signal}_EXPORTER")).is_some_and(|v| v.trim() == "none");
    let to = var(&format!("OTEL_EXPORTER_OTLP_{signal}_ENDPOINT"))
        .or(var("OTEL_EXPORTER_OTLP_ENDPOINT"));
    !off && to.is_some()
}

/// Who sends: `OTEL_SERVICE_NAME` and `OTEL_RESOURCE_ATTRIBUTES`, else `lox-web`.
pub fn resource() -> Resource {
    let name = Key::new("service.name");
    let mut resource = Resource::builder()
        .with_attribute(KeyValue::new("service.version", env!("CARGO_PKG_VERSION")));
    if (Resource::builder().build().get(&name))
        .is_none_or(|n| n.as_str().starts_with("unknown_service"))
    {
        resource = resource.with_service_name("lox-web");
    }
    resource.build()
}

static LOGGER: OnceLock<SdkLogger> = OnceLock::new();
/// Whether logs may hold what the user, the model or the house says.
static CONTENT: AtomicBool = AtomicBool::new(false);

/// Keeps the exporters. [`Telemetry::close`] sends what is left.
#[derive(Default)]
pub struct Telemetry {
    logger: Option<SdkLoggerProvider>,
    meter: Option<SdkMeterProvider>,
}

impl Telemetry {
    pub fn new(content: bool) -> Result<Telemetry> {
        CONTENT.store(content, Ordering::Relaxed);
        let logs = wanted("LOGS");
        let metrics = wanted("METRICS");
        if !logs && !metrics {
            return Ok(Telemetry::default());
        }
        crate::util::install_tls_provider();
        let logger = logs
            .then(|| -> Result<_> {
                // reads the endpoint and the headers itself
                let exporter = opentelemetry_otlp::LogExporter::builder()
                    .with_http()
                    .with_protocol(Protocol::HttpBinary)
                    .build()
                    .context("Cannot set up logs")?;
                Ok(SdkLoggerProvider::builder()
                    .with_batch_exporter(exporter)
                    .with_resource(resource())
                    .build())
            })
            .transpose()?;
        let meter = metrics
            .then(|| -> Result<_> {
                let exporter = opentelemetry_otlp::MetricExporter::builder()
                    .with_http()
                    .with_protocol(Protocol::HttpBinary)
                    .build()
                    .context("Cannot set up metrics")?;
                Ok(SdkMeterProvider::builder()
                    .with_periodic_exporter(exporter)
                    .with_resource(resource())
                    .build())
            })
            .transpose()?;
        if let Some(l) = &logger {
            let _ = LOGGER.set(l.logger("loxli"));
        }
        if let Some(m) = &meter {
            opentelemetry::global::set_meter_provider(m.clone());
        }
        Ok(Telemetry { logger, meter })
    }

    /// Send what is left. Blocks.
    pub fn close(&self) {
        if let Some(l) = &self.logger {
            let _ = l.shutdown_with_timeout(LAST_EXPORT);
        }
        if let Some(m) = &self.meter {
            let _ = m.shutdown_with_timeout(LAST_EXPORT);
        }
    }
}

/// Whether logs and metrics may hold content.
pub fn content() -> bool {
    CONTENT.load(Ordering::Relaxed)
}

/// Print a line to stderr, as before, and send it as a log record.
pub fn log(severity: Severity, text: &str) {
    eprintln!("{text}");
    send(severity, text);
}

/// Print `what: detail` to stderr, and send it as a log record. Without
/// content the record says `what` only: `detail` may quote the source or
/// another service.
pub fn report(severity: Severity, what: &str, detail: &str) {
    let text = format!("{what}: {detail}");
    eprintln!("{text}");
    send(severity, if content() { &text } else { what });
}

/// Send a log record only.
pub fn send(severity: Severity, text: &str) {
    let Some(logger) = LOGGER.get() else { return };
    let mut r = logger.create_log_record();
    r.set_timestamp(SystemTime::now());
    r.set_severity_number(severity);
    r.set_severity_text(match severity {
        Severity::Error => "ERROR",
        Severity::Warn => "WARN",
        _ => "INFO",
    });
    r.set_body(AnyValue::from(text.to_string()));
    logger.emit(r);
}

/// `eprintln!`, and a log record of severity WARN.
macro_rules! log_warn {
    ($($t:tt)*) => {
        $crate::web::telemetry::log(opentelemetry::logs::Severity::Warn, &format!($($t)*))
    };
}

pub(crate) use log_warn;

pub struct Metrics {
    pub http_duration: Histogram<f64>,
    pub turns: Histogram<f64>,
    pub llm_ttft: Histogram<f64>,
    pub llm_tokens: Counter<u64>,
    pub llm_cost: Counter<f64>,
    pub llm_errors: Counter<u64>,
    pub tool_duration: Histogram<f64>,
    pub saves: Histogram<f64>,
    pub disconnects: Counter<u64>,
    pub updates: Counter<u64>,
}

/// The instruments; they do nothing while metrics are off.
pub fn metrics() -> &'static Metrics {
    static METRICS: OnceLock<Metrics> = OnceLock::new();
    METRICS.get_or_init(|| {
        let m = opentelemetry::global::meter("loxli");
        Metrics {
            http_duration: m
                .f64_histogram("http.server.request.duration")
                .with_unit("s")
                .build(),
            turns: m
                .f64_histogram("loxli.assistant.turn.duration")
                .with_unit("s")
                .with_description("From a message to the answer, by outcome")
                .build(),
            llm_ttft: m
                .f64_histogram("loxli.llm.time_to_first_token")
                .with_unit("s")
                .build(),
            llm_tokens: m
                .u64_counter("loxli.llm.tokens")
                .with_description("By type: input, output, cache_read, cache_write")
                .build(),
            llm_cost: m
                .f64_counter("loxli.llm.cost")
                .with_unit("USD")
                .with_description("As the AI gateway reports it")
                .build(),
            llm_errors: m.u64_counter("loxli.llm.errors").build(),
            tool_duration: m
                .f64_histogram("loxli.tool.duration")
                .with_unit("s")
                .with_description("By tool and outcome")
                .build(),
            saves: m
                .f64_histogram("loxli.save.duration")
                .with_unit("s")
                .with_description("Saves to the Miniserver, by outcome")
                .build(),
            disconnects: m
                .u64_counter("loxli.miniserver.disconnects")
                .with_description("Lost connections to the Miniserver")
                .build(),
            updates: m
                .u64_counter("loxli.miniserver.state_updates")
                .with_description("State changes the Miniserver sent")
                .build(),
        }
    })
}

/// Record the time since `started` with `attributes`.
pub fn took(h: &Histogram<f64>, started: Instant, attributes: &[KeyValue]) {
    h.record(started.elapsed().as_secs_f64(), attributes);
}

/// Middleware: the request-duration metric for every request, and a span for
/// each change (not for reads, which the pages make all the time). The route is
/// its template, never the raw path.
pub async fn observe(State(app): S, request: Request, next: Next) -> Response {
    let route = request
        .extensions()
        .get::<MatchedPath>()
        .map_or_else(|| "static".to_string(), |p| p.as_str().to_string());
    let method = request.method().to_string();
    let span = (!request.method().is_safe()).then(|| {
        let s = app.trace.request(format!("{method} {route}"));
        s.set("http.request.method", method.clone());
        s.set("http.route", route.clone());
        s
    });
    let started = Instant::now();
    let response = next.run(request).await;
    let status = response.status().as_u16();
    took(
        &metrics().http_duration,
        started,
        &[
            KeyValue::new("http.route", route.clone()),
            KeyValue::new("http.request.method", method),
            KeyValue::new("http.response.status_code", i64::from(status)),
        ],
    );
    if let Some(s) = span {
        s.set("http.response.status_code", i64::from(status));
        if status >= 500 {
            s.failed("server error", &status.to_string());
        }
        s.end();
    } else if status >= 500 {
        log_warn!("loxli web: {route} answered {status}");
    }
    response
}
