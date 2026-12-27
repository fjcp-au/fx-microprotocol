//! The `tracing` layer: turns each event into a log line and writes it.

use std::fmt::{self, Debug, Write as _};
use std::io::Write as _;
use std::path::PathBuf;
use std::sync::Mutex;

use microprotocol_util::clock::LocalTime;
use tracing::field::{Field, Visit};
use tracing::metadata::LevelFilter;
use tracing::subscriber::Interest;
use tracing::{Event, Metadata, Subscriber};
use tracing_subscriber::layer::Context;
use tracing_subscriber::Layer;

use crate::level::Level;
use crate::line::format_line;
use crate::writer::Writer;

/// what a program chooses about its logging
#[derive(Debug, Clone)]
pub struct Options {
    /// lines below this level are dropped
    pub level: Level,
    /// the agent's macromail address, or its name when it has none, when the program runs for one
    pub agent: Option<String>,
    /// also write each line to stderr
    pub stderr: bool,
}

impl Options {
    pub fn new(level: Level) -> Self {
        Options { level, agent: None, stderr: false }
    }

    pub fn agent(mut self, address: impl Into<String>) -> Self {
        self.agent = Some(address.into());
        self
    }

    pub fn stderr(mut self, on: bool) -> Self {
        self.stderr = on;
        self
    }
}

impl Default for Options {
    fn default() -> Self {
        Options::new(Level::DEFAULT)
    }
}

/// the field `critical!` sets on an error event
pub(crate) const CRITICAL_FIELD: &str = "critical";

pub struct LogLayer {
    options: Options,
    pid: u32,
    /// `None`: stderr only
    writer: Option<Mutex<Writer>>,
}

impl LogLayer {
    /// a layer that writes to the folder `dir`
    pub fn to_dir(dir: impl Into<PathBuf>, options: Options) -> Self {
        LogLayer { options, pid: std::process::id(), writer: Some(Mutex::new(Writer::new(dir))) }
    }

    /// a layer that writes to stderr alone
    pub fn to_stderr(options: Options) -> Self {
        let options = Options { stderr: true, ..options };
        LogLayer { options, pid: std::process::id(), writer: None }
    }

    /// the most verbose `tracing` level that can reach a line: `error` for `critical` too, since only the event says it is critical
    fn max_filter(&self) -> LevelFilter {
        match self.options.level {
            Level::Trace => LevelFilter::TRACE,
            Level::Debug => LevelFilter::DEBUG,
            Level::Info => LevelFilter::INFO,
            Level::Warning => LevelFilter::WARN,
            Level::Error | Level::Critical => LevelFilter::ERROR,
        }
    }

    fn wants(&self, level: tracing::Level) -> bool {
        level <= self.max_filter()
    }

    fn emit(&self, now: &LocalTime, level: Level, target: &str, text: &str) {
        let line = format_line(now, level, self.pid, self.options.agent.as_deref(), target, text);
        if let Some(writer) = &self.writer {
            let mut writer = writer.lock().unwrap_or_else(|e| e.into_inner());
            // a failed log write is never the program's error
            let _ = writer.write_line(now, &line);
        }
        if self.options.stderr {
            let _ = writeln!(std::io::stderr().lock(), "{line}");
        }
    }
}

impl<S: Subscriber> Layer<S> for LogLayer {
    // a callsite below the level is never built, so its fields are never formatted
    fn register_callsite(&self, meta: &'static Metadata<'static>) -> Interest {
        if self.wants(*meta.level()) {
            Interest::always()
        } else {
            Interest::never()
        }
    }

    fn enabled(&self, meta: &Metadata<'_>, _ctx: Context<'_, S>) -> bool {
        self.wants(*meta.level())
    }

    fn max_level_hint(&self) -> Option<LevelFilter> {
        Some(self.max_filter())
    }

    fn on_event(&self, event: &Event<'_>, _ctx: Context<'_, S>) {
        let meta = event.metadata();
        if !self.wants(*meta.level()) {
            return;
        }
        let mut fields = Fields::default();
        event.record(&mut fields);
        let level = level_of(*meta.level(), fields.critical);
        if level < self.options.level {
            return;
        }
        self.emit(&LocalTime::now(), level, short_target(meta.target()), &fields.text());
    }
}

fn level_of(level: tracing::Level, critical: bool) -> Level {
    match level {
        tracing::Level::TRACE => Level::Trace,
        tracing::Level::DEBUG => Level::Debug,
        tracing::Level::INFO => Level::Info,
        tracing::Level::WARN => Level::Warning,
        _ if critical => Level::Critical,
        _ => Level::Error,
    }
}

/// `microprotocol_util::audit` is logged as `audit`: the program says which it is, the folder names it
fn short_target(target: &str) -> &str {
    target.split_once("::").map_or(target, |(_, rest)| rest)
}

/// an event's message, and its other fields as ` name=value` (text values quoted, so one with a space reads plainly)
#[derive(Default)]
struct Fields {
    message: String,
    others: String,
    critical: bool,
}

impl Fields {
    fn text(&self) -> String {
        format!("{}{}", self.message, self.others)
    }

    fn other(&mut self, name: &str, value: fmt::Arguments<'_>) {
        let _ = write!(self.others, " {name}={value}");
    }
}

impl Visit for Fields {
    fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
        match field.name() {
            "message" => {
                let _ = write!(self.message, "{value:?}");
            }
            n if n.starts_with("log.") => {}
            n => self.other(n, format_args!("{value:?}")),
        }
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        match field.name() {
            "message" => self.message.push_str(value),
            n if n.starts_with("log.") => {}
            n => self.other(n, format_args!("{value:?}")),
        }
    }

    fn record_bool(&mut self, field: &Field, value: bool) {
        if field.name() == CRITICAL_FIELD {
            self.critical = value;
        } else {
            self.other(field.name(), format_args!("{value}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_map_and_critical_is_an_error_event_with_the_field() {
        assert_eq!(level_of(tracing::Level::TRACE, false), Level::Trace);
        assert_eq!(level_of(tracing::Level::WARN, false), Level::Warning);
        assert_eq!(level_of(tracing::Level::ERROR, false), Level::Error);
        assert_eq!(level_of(tracing::Level::ERROR, true), Level::Critical);
        assert_eq!(level_of(tracing::Level::INFO, true), Level::Info);
    }

    #[test]
    fn the_target_loses_its_crate() {
        assert_eq!(short_target("microprotocol_util::audit"), "audit");
        assert_eq!(short_target("fx_microharness::core::turn"), "core::turn");
        assert_eq!(short_target("panic"), "panic");
    }
}
