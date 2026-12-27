//! The shared part of a program's `--check-data` (fx-agents-arch
//! `docs/fresh-install-design.md`): what a check finds, and how a program
//! prints it and picks its exit code.
//!
//! The checks themselves live beside the formats they read
//! (`config_tiers::check_data`, `sessionlog::check_log`,
//! `segment::check_conversation`); a program adds its own for its own files,
//! gathers every finding, and hands them to [`run`]:
//!
//! ```
//! use microprotocol_util::datacheck::{self, DataFinding};
//!
//! fn check_data() -> Result<Vec<DataFinding>, String> {
//!     let mut findings = Vec::new();
//!     // each location the program reads: its config, its state, ...
//!     findings.extend(vec![DataFinding::new("/x/config.toml", "config version 1; this release reads version 2 only")]);
//!     Ok(findings)
//! }
//!
//! let (mut out, mut err) = (Vec::new(), Vec::new());
//! let code = datacheck::run(check_data, &mut out, &mut err);
//! assert_eq!(code, 1);
//! assert_eq!(String::from_utf8(out).unwrap(),
//!            "{\"path\":\"/x/config.toml\",\"reason\":\"config version 1; this release reads version 2 only\"}\n");
//! ```
//!
//! A program's startup runs the same check, and refuses to start on any
//! finding: it prints [`lines`] and a pointer to the installer and to
//! fx-microscope's safe mode, and exits 1.

use std::io::Write;
use std::path::{Path, PathBuf};

use serde_json::json;

/// the exit code of a check that found nothing
pub const EXIT_CURRENT: i32 = 0;
/// the exit code of a check that listed something
pub const EXIT_FOUND: i32 = 1;
/// the exit code of a check that itself failed
pub const EXIT_FAILED: i32 = 2;

/// one file a program cannot read, and why
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataFinding {
    pub path: PathBuf,
    pub reason: String,
}

impl DataFinding {
    pub fn new(path: impl Into<PathBuf>, reason: impl Into<String>) -> Self {
        DataFinding { path: path.into(), reason: reason.into() }
    }

    /// the finding as its JSON line: `{"path":"...","reason":"..."}`, no newline
    pub fn line(&self) -> String {
        json!({"path": self.path.to_string_lossy(), "reason": self.reason}).to_string()
    }
}

/// the findings' JSON lines, one per finding, each ending in a newline
pub fn lines(findings: &[DataFinding]) -> String {
    findings.iter().map(|f| format!("{}\n", f.line())).collect()
}

/// print the findings as JSON lines to `out`; the exit code of a check that
/// ran: 0 for none, 1 for any
pub fn report(findings: &[DataFinding], out: &mut impl Write) -> i32 {
    if findings.is_empty() {
        return EXIT_CURRENT;
    }
    match out.write_all(lines(findings).as_bytes()) {
        Ok(()) => EXIT_FOUND,
        Err(_) => EXIT_FAILED,
    }
}

/// run a program's check and give its exit code: its findings go to `out` as
/// JSON lines (0 for none, 1 for any); a check that itself failed writes its
/// message to `err` and gives 2. It reads only, and so does this
pub fn run(check: impl FnOnce() -> Result<Vec<DataFinding>, String>, out: &mut impl Write, err: &mut impl Write) -> i32 {
    match check() {
        Ok(findings) => report(&findings, out),
        Err(message) => {
            let _ = writeln!(err, "error: the data check failed: {message}");
            EXIT_FAILED
        }
    }
}

/// the finding for a failure of the form `error: <path> <what>` (the form the
/// loaders of this repo use): the reason is `<what>`; any other message is the
/// reason as it is
pub fn finding_from_error(path: &Path, message: &str) -> DataFinding {
    let text = message.strip_prefix("error: ").unwrap_or(message);
    let own = format!("{} ", path.display());
    let reason = text.strip_prefix(own.as_str()).unwrap_or(text);
    DataFinding::new(path, reason)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_found_prints_nothing_and_exits_0() {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        assert_eq!(run(|| Ok(vec![]), &mut out, &mut err), 0);
        assert!(out.is_empty() && err.is_empty());
    }

    #[test]
    fn findings_are_json_lines_and_exit_1() {
        let findings = vec![DataFinding::new("/a \"b\"", "no header"), DataFinding::new("/c", "version 2")];
        let mut out = Vec::new();
        assert_eq!(report(&findings, &mut out), 1);
        let text = String::from_utf8(out).unwrap();
        assert_eq!(text, "{\"path\":\"/a \\\"b\\\"\",\"reason\":\"no header\"}\n{\"path\":\"/c\",\"reason\":\"version 2\"}\n");
        assert_eq!(text, lines(&findings));
        let first: serde_json::Value = serde_json::from_str(text.lines().next().unwrap()).unwrap();
        assert_eq!(first["path"], "/a \"b\"");
    }

    #[test]
    fn a_failed_check_says_so_on_err_and_exits_2() {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        assert_eq!(run(|| Err("cannot list /x".into()), &mut out, &mut err), 2);
        assert!(out.is_empty());
        assert_eq!(String::from_utf8(err).unwrap(), "error: the data check failed: cannot list /x\n");
    }

    #[test]
    fn a_failed_write_is_a_failed_check() {
        struct Broken;
        impl Write for Broken {
            fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
                Err(std::io::Error::other("closed"))
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        assert_eq!(report(&[DataFinding::new("/a", "x")], &mut Broken), 2);
    }

    #[test]
    fn an_error_message_loses_its_prefix_and_path() {
        let path = Path::new("/c/config.toml");
        assert_eq!(finding_from_error(path, "error: /c/config.toml is config version 1; this release reads version 2 only"),
                   DataFinding::new(path, "is config version 1; this release reads version 2 only"));
        assert_eq!(finding_from_error(path, "unreadable"), DataFinding::new(path, "unreadable"));
    }
}
