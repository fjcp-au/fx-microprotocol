//! Start-up: the level from a flag and a config, the subscriber, the panic hook.

use std::io;
use std::panic;
use std::path::{Path, PathBuf};

use microprotocol_util::locations::state_dir;
use tracing::Subscriber;
use tracing_subscriber::layer::SubscriberExt;

use crate::layer::{LogLayer, Options};
use crate::level::{Level, ParseLevelError};

/// The level to log at: the command-line flag, else the config value, else info.
///
/// An empty or whitespace-only value counts as unset (an exported empty variable is common).
///
/// An unknown level is an error naming the value, so the program can refuse to start.
pub fn resolve(flag: Option<&str>, config: Option<&str>) -> Result<Level, ParseLevelError> {
    fn set(value: Option<&str>) -> Option<&str> {
        value.filter(|t| !t.trim().is_empty())
    }
    match set(flag).or(set(config)) {
        Some(text) => text.parse(),
        None => Ok(Level::DEFAULT),
    }
}

/// `$(user-state)/logs/<program>/`
pub fn log_dir(program: &str) -> io::Result<PathBuf> {
    if program.is_empty() || program.contains('/') || program.starts_with('.') {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("not a program name: `{program}`")));
    }
    Ok(state_dir().join("logs").join(program))
}

/// A subscriber that writes to the folder `dir`; for tests, with `tracing::subscriber::with_default`.
pub fn subscriber(dir: impl AsRef<Path>, options: Options) -> impl Subscriber + Send + Sync {
    tracing_subscriber::registry().with(LogLayer::to_dir(dir.as_ref(), options))
}

/// A subscriber that writes to stderr alone.
pub fn stderr_subscriber(options: Options) -> impl Subscriber + Send + Sync {
    tracing_subscriber::registry().with(LogLayer::to_stderr(options))
}

/// Logs the program's `tracing` events to `$(user-state)/logs/<program>/`, and its panics.
///
/// - Call it once, first in `main`
/// - A second call is an error, and changes nothing
pub fn init(program: &str, options: Options) -> io::Result<()> {
    let dir = log_dir(program)?;
    set_global(subscriber(dir, options))
}

/// For workers and one-shot children: the same lines, to stderr alone (their parent logs them).
pub fn init_stderr(options: Options) -> io::Result<()> {
    set_global(stderr_subscriber(options))
}

fn set_global(subscriber: impl Subscriber + Send + Sync) -> io::Result<()> {
    tracing::subscriber::set_global_default(subscriber).map_err(io::Error::other)?;
    install_panic_hook();
    Ok(())
}

/// A panic in the main thread is `critical`, in another thread `error`; the previous hook runs after.
pub fn install_panic_hook() {
    let previous = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        let name = thread.name().unwrap_or("unnamed");
        let place = info.location().map_or_else(String::new, |l| format!(" at {}:{}", l.file(), l.line()));
        let payload = info.payload();
        let message = payload
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| payload.downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "(not text)".to_string());
        if name == "main" {
            crate::critical!(target: "panic", "panic in thread {name}{place}: {message}");
        } else {
            tracing::error!(target: "panic", "panic in thread {name}{place}: {message}");
        }
        previous(info);
    }));
}

/// An error event the layer writes as `critical`: the program cannot go on.
///
/// `critical!("cannot start: {e}")`, like `tracing::error!`.
#[macro_export]
macro_rules! critical {
    (target: $target:expr, $($arg:tt)+) => {
        $crate::__tracing::error!(target: $target, critical = true, $($arg)+)
    };
    ($($arg:tt)+) => {
        $crate::__tracing::error!(critical = true, $($arg)+)
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_flag_beats_the_config_beats_info() {
        assert_eq!(resolve(Some("debug"), Some("error")).unwrap(), Level::Debug);
        assert_eq!(resolve(None, Some("error")).unwrap(), Level::Error);
        assert_eq!(resolve(None, None).unwrap(), Level::Info);
    }

    #[test]
    fn an_empty_or_blank_value_counts_as_unset() {
        assert_eq!(resolve(Some(""), Some("error")).unwrap(), Level::Error);
        assert_eq!(resolve(Some("  \t"), Some("error")).unwrap(), Level::Error);
        assert_eq!(resolve(Some("debug"), Some("")).unwrap(), Level::Debug);
        assert_eq!(resolve(Some(""), Some(" ")).unwrap(), Level::Info);
        assert_eq!(resolve(Some(""), None).unwrap(), Level::Info);
        assert_eq!(resolve(None, Some("")).unwrap(), Level::Info);
    }

    #[test]
    fn an_unknown_level_names_the_value() {
        let e = resolve(Some("loud"), None).unwrap_err();
        assert!(e.to_string().contains("`loud`"), "{e}");
        let e = resolve(None, Some("verbose")).unwrap_err();
        assert!(e.to_string().contains("`verbose`"), "{e}");
        // the flag wins, so a bad config is never read
        assert!(resolve(Some("info"), Some("verbose")).is_ok());
    }

    #[test]
    fn a_program_name_is_one_plain_folder() {
        assert!(log_dir("fx-microharness").unwrap().ends_with("logs/fx-microharness"));
        for bad in ["", "a/b", ".hidden", ".."] {
            assert!(log_dir(bad).is_err(), "{bad}");
        }
    }
}
