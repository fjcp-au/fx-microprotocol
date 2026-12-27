//! The line: `<time> <level> pid <pid> [agent <address>] <target>: <text>`.

use crate::Level;
use microprotocol_util::clock::LocalTime;

/// a line past this many bytes is cut
pub const MAX_LINE_BYTES: usize = 64 * 1024;

/// bytes kept free for the cut note, `… (cut, N bytes)`
const CUT_RESERVE: usize = 40;

/// One line, without its line break.
///
/// - `time`: written by `LocalTime::iso_millis()`, so it carries its offset
/// - `agent`: the agent's mail address, or its name when it has none; absent outside an agent's processes
/// - `target`: where in the code (a module's last parts, or a Swift logger's category)
/// - `text`: a line break in it is written `\n`, a carriage return `\r`
pub fn format_line(time: &LocalTime, level: Level, pid: u32, agent: Option<&str>, target: &str, text: &str) -> String {
    let mut line = String::with_capacity(64 + target.len() + text.len());
    line.push_str(&time.iso_millis());
    line.push(' ');
    line.push_str(level.as_str());
    line.push_str(" pid ");
    line.push_str(&pid.to_string());
    if let Some(agent) = agent {
        line.push_str(" agent ");
        line.push_str(agent);
    }
    line.push(' ');
    line.push_str(target);
    line.push_str(": ");
    line.push_str(&text.replace('\n', "\\n").replace('\r', "\\r"));
    cut(line)
}

/// A line past `MAX_LINE_BYTES` keeps its first `MAX_LINE_BYTES - 40` bytes (backed off to a
/// character boundary) and ends `… (cut, N bytes)`, N being the bytes dropped.
fn cut(mut line: String) -> String {
    if line.len() <= MAX_LINE_BYTES {
        return line;
    }
    let mut kept = MAX_LINE_BYTES - CUT_RESERVE;
    while !line.is_char_boundary(kept) {
        kept -= 1;
    }
    let dropped = line.len() - kept;
    line.truncate(kept);
    line.push_str(&format!("… (cut, {dropped} bytes)"));
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-12-05T00:12:03.481+08:00
    fn time() -> LocalTime {
        LocalTime {
            year: 2026,
            month: 12,
            day: 5,
            hour: 0,
            minute: 12,
            second: 3,
            millis: 481,
            offset: 8 * 3600,
            epoch: 1_796_400_723,
        }
    }

    #[test]
    fn a_line_has_its_parts_in_order() {
        assert_eq!(
            format_line(&time(), Level::Info, 4242, None, "hub", "client connected"),
            "2026-12-05T00:12:03.481+08:00 info pid 4242 hub: client connected"
        );
        assert_eq!(
            format_line(&time(), Level::Warning, 7, Some("arch/designer"), "nav::level", "retry"),
            "2026-12-05T00:12:03.481+08:00 warning pid 7 agent arch/designer nav::level: retry"
        );
    }

    #[test]
    fn a_line_break_in_the_text_is_written_as_backslash_n() {
        let l = format_line(&time(), Level::Error, 1, None, "hub", "two\nlines");
        assert!(l.ends_with("hub: two\\nlines"), "{l}");
        assert!(!l.contains('\n'));
    }

    #[test]
    fn a_carriage_return_in_the_text_is_written_as_backslash_r() {
        let l = format_line(&time(), Level::Warning, 5, None, "child", "a\r\nb\rc");
        assert!(l.ends_with("child: a\\r\\nb\\rc"), "{l}");
        assert!(!l.contains('\r') && !l.contains('\n'));
    }

    #[test]
    fn a_long_line_is_cut_with_a_note() {
        let l = format_line(&time(), Level::Info, 4242, None, "hub", &"a".repeat(70_000));
        // the head is 49 bytes, so 70_049 in all, and 65_496 are kept
        assert!(l.ends_with("… (cut, 4553 bytes)"), "{}", &l[l.len() - 30..]);
        assert_eq!(l.len(), 65_496 + "… (cut, 4553 bytes)".len());
        assert!(l.len() <= MAX_LINE_BYTES);
    }

    #[test]
    fn a_cut_never_splits_a_character() {
        // 'é' is two bytes: the keep point lands inside one
        let l = format_line(&time(), Level::Info, 4242, None, "hub", &"é".repeat(40_000));
        assert!(l.contains("é… (cut, 14554 bytes)"));
        assert_eq!(l.len(), 65_517);
        assert!(l.len() <= MAX_LINE_BYTES);
    }

    #[test]
    fn a_line_at_the_limit_is_not_cut() {
        let head = format_line(&time(), Level::Info, 4242, None, "hub", "").len();
        let l = format_line(&time(), Level::Info, 4242, None, "hub", &"b".repeat(MAX_LINE_BYTES - head));
        assert_eq!(l.len(), MAX_LINE_BYTES);
        assert!(!l.contains("(cut"));
    }
}
