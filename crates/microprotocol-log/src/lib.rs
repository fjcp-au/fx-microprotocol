//! The suite's plain logs: one kind of file, in one place, for every program.
//!
//! - **The line** (`format_line`): `<time> <level> pid <pid> [agent <address>] <target>: <text>`
//! - **The levels** (`Level`): trace, debug, info, warning, error, critical
//! - **The file names** (`file_name`, `parse_file_name`): the local time of a file's first line, with its offset
//! - **The writer** (`Writer`): `current.log`, the rotate lock, midnight in the file's offset, 10 MiB, 30 days, and `../KEEP-SINCE`
//!
//! Swift (`FXLog`) and Python (`fx_macromail.log`) write the same files, and test against `tests/fixture/`.
//! - **The `tracing` layer** (`LogLayer`, `Options`): each event becomes a line; libraries use the `tracing` macros
//! - **Start-up** (`init`, `init_stderr`, `resolve`, `critical!`, the panic hook): see docs/logging.md

mod init;
mod layer;
mod level;
mod line;
mod name;
mod writer;

#[doc(hidden)]
pub use tracing as __tracing;

pub use init::{init, init_stderr, install_panic_hook, log_dir, resolve, stderr_subscriber, subscriber};
pub use layer::{LogLayer, Options};
pub use level::{Level, ParseLevelError};
pub use line::{format_line, MAX_LINE_BYTES};
pub use name::{expired, expired_keeping, file_name, local_time, parse_file_name, parse_keep_since, FileStamp, KEEP_DAYS, KEEP_SINCE};
pub use writer::{must_rotate, Writer, CURRENT, LOCK, MAX_FILE_BYTES};
