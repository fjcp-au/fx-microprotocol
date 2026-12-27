//! The layer, end to end: events in, lines in `current.log` out.

use microprotocol_log::{critical, subscriber, Options, Level, CURRENT};
use std::fs;
use std::path::Path;

fn lines(dir: &Path) -> Vec<String> {
    fs::read_to_string(dir.join(CURRENT)).unwrap_or_default().lines().map(String::from).collect()
}

/// the part after the time: `<level> pid <pid> [agent <address>] <target>: <text>`
fn after_time(line: &str) -> &str {
    line.split_once(' ').unwrap().1
}

fn run(options: Options, f: impl FnOnce()) -> (tempfile::TempDir, Vec<String>) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("logs");
    tracing::subscriber::with_default(subscriber(&dir, options), f);
    let got = lines(&dir);
    (tmp, got)
}

#[test]
fn an_event_is_one_line_with_its_level_target_and_text() {
    let (_t, got) = run(Options::new(Level::Info), || {
        tracing::info!(target: "microprotocol_util::audit", "opened {}", "x");
    });
    assert_eq!(got.len(), 1);
    let pid = std::process::id();
    assert_eq!(after_time(&got[0]), format!("info pid {pid} audit: opened x"));
}

#[test]
fn the_agent_is_in_the_line() {
    let (_t, got) = run(Options::new(Level::Info).agent("mitp/engineer"), || tracing::warn!(target: "t", "w"));
    let pid = std::process::id();
    assert_eq!(after_time(&got[0]), format!("warning pid {pid} agent mitp/engineer t: w"));
}

#[test]
fn lines_below_the_level_are_dropped() {
    let (_t, got) = run(Options::new(Level::Warning), || {
        tracing::trace!("t");
        tracing::debug!("d");
        tracing::info!("i");
        tracing::warn!("w");
        tracing::error!("e");
    });
    assert_eq!(got.len(), 2, "{got:?}");
    assert!(after_time(&got[0]).starts_with("warning "));
    assert!(after_time(&got[1]).starts_with("error "));
}

#[test]
fn critical_is_written_as_critical_and_plain_errors_are_not() {
    let (_t, got) = run(Options::new(Level::Critical), || {
        tracing::error!("plain");
        critical!("cannot go on: {}", 7);
        critical!(target: "boot", "no folder");
    });
    assert_eq!(got.len(), 2, "{got:?}");
    assert!(after_time(&got[0]).starts_with("critical "));
    assert!(got[0].ends_with(": cannot go on: 7"), "{}", got[0]);
    assert!(got[1].contains(" boot: no folder"), "{}", got[1]);
}

#[test]
fn other_fields_follow_the_message() {
    let (_t, got) = run(Options::new(Level::Info), || {
        tracing::info!(target: "t", user = "ann smith", n = 3, ok = true, "hello");
    });
    assert!(got[0].ends_with("t: hello user=\"ann smith\" n=3 ok=true"), "{}", got[0]);
}

struct Probe<'a>(&'a std::cell::Cell<u32>);

impl std::fmt::Debug for Probe<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.set(self.0.get() + 1);
        f.write_str("probe")
    }
}

#[test]
fn an_event_below_the_level_is_never_formatted() {
    let calls = std::cell::Cell::new(0);
    let (_t, got) = run(Options::new(Level::Info), || {
        for _ in 0..3 {
            tracing::debug!(p = ?Probe(&calls), "d");
            tracing::trace!(p = ?Probe(&calls), "t");
        }
        tracing::info!(p = ?Probe(&calls), "i");
    });
    assert_eq!(calls.get(), 1, "only the info event is formatted");
    assert_eq!(got.len(), 1);
}

#[test]
fn a_critical_threshold_still_reaches_error_callsites() {
    let calls = std::cell::Cell::new(0);
    let (_t, got) = run(Options::new(Level::Critical), || {
        tracing::warn!(p = ?Probe(&calls), "w");
        tracing::error!("plain");
        critical!(p = ?Probe(&calls), "fatal");
    });
    assert_eq!(calls.get(), 1, "the warning is not formatted");
    assert_eq!(got.len(), 1);
    assert!(got[0].contains(" critical pid "), "{}", got[0]);
}

#[test]
fn a_line_break_in_the_text_stays_on_one_line() {
    let (_t, got) = run(Options::new(Level::Info), || tracing::info!(target: "t", "a\nb"));
    assert_eq!(got.len(), 1);
    assert!(got[0].ends_with("t: a\\nb"), "{}", got[0]);
}

#[test]
fn the_folder_is_made_private() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("logs").join("prog");
    tracing::subscriber::with_default(subscriber(&dir, Options::new(Level::Info)), || tracing::info!("x"));
    assert_eq!(fs::metadata(&dir).unwrap().permissions().mode() & 0o777, 0o700);
}
