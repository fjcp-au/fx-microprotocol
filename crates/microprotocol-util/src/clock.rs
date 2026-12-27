//! Local wall-clock time, in the suite's formats:
//! log timestamps (`2026-10-14T10:05:09.123+11:00`), conversation stamps
//! (`2026-10-14-100509+1100`) and the denial log's `%Y-%m-%d %H:%M:%S`.
//! The machine's own zone, via the C library --- never a hardcoded city.

use std::time::{SystemTime, UNIX_EPOCH};

extern "C" {
    fn tzset();
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalTime {
    pub year: i64,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
    pub millis: u32,
    /// seconds east of UTC
    pub offset: i64,
    /// seconds since the epoch (UTC)
    pub epoch: i64,
}

impl LocalTime {
    pub fn now() -> Self {
        Self::at(SystemTime::now())
    }

    pub fn at(t: SystemTime) -> Self {
        let d = t.duration_since(UNIX_EPOCH).unwrap_or_default();
        let secs = d.as_secs() as libc::time_t;
        // SAFETY: localtime_r writes into our zeroed struct; tzset reads TZ
        let tm = unsafe {
            tzset();
            let mut tm: libc::tm = std::mem::zeroed();
            libc::localtime_r(&secs, &mut tm);
            tm
        };
        LocalTime {
            year: tm.tm_year as i64 + 1900,
            month: tm.tm_mon as u32 + 1,
            day: tm.tm_mday as u32,
            hour: tm.tm_hour as u32,
            minute: tm.tm_min as u32,
            second: tm.tm_sec as u32,
            millis: d.subsec_millis(),
            offset: tm.tm_gmtoff as i64,
            epoch: secs as i64,
        }
    }

    fn offset_parts(&self) -> (char, i64, i64) {
        let sign = if self.offset < 0 { '-' } else { '+' };
        let abs = self.offset.abs();
        (sign, abs / 3600, abs % 3600 / 60)
    }

    /// `datetime.isoformat(timespec="seconds")` of an aware local datetime
    pub fn iso_seconds(&self) -> String {
        let (s, h, m) = self.offset_parts();
        format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}{s}{h:02}:{m:02}",
                self.year, self.month, self.day, self.hour, self.minute, self.second)
    }

    /// `datetime.isoformat(timespec="milliseconds")`
    pub fn iso_millis(&self) -> String {
        let (s, h, m) = self.offset_parts();
        format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}{s}{h:02}:{m:02}",
                self.year, self.month, self.day, self.hour, self.minute, self.second, self.millis)
    }

    /// `%Y-%m-%d-%H%M%S%z` --- a conversation's stamp
    pub fn stamp(&self) -> String {
        let (s, h, m) = self.offset_parts();
        format!("{:04}-{:02}-{:02}-{:02}{:02}{:02}{s}{h:02}{m:02}",
                self.year, self.month, self.day, self.hour, self.minute, self.second)
    }

    /// `%Y-%m-%d %H:%M:%S`
    pub fn ymd_hms(&self) -> String {
        format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", self.year, self.month, self.day, self.hour, self.minute, self.second)
    }

    /// `%Y-%m-%d %H:%M:%S%:z` --- an aware local time, as an audit entry's `at` is
    pub fn ymd_hms_offset(&self) -> String {
        let (s, h, m) = self.offset_parts();
        format!("{} {:02}:{:02}:{:02}{s}{h:02}:{m:02}", self.ymd(), self.hour, self.minute, self.second)
    }

    /// `%Y-%m-%d`
    fn ymd(&self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }

    /// `%Y-%m-%d %H:%M`
    pub fn ymd_hm(&self) -> String {
        format!("{:04}-{:02}-{:02} {:02}:{:02}", self.year, self.month, self.day, self.hour, self.minute)
    }

    /// `%H:%M:%S`
    pub fn hms(&self) -> String {
        format!("{:02}:{:02}:{:02}", self.hour, self.minute, self.second)
    }
}

/// days since 1970-01-01 of a civil date (Howard Hinnant's algorithm)
pub fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// the civil date of a count of days since 1970-01-01 (Hinnant's inverse)
pub fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// `%Y-%m-%dT%H%M%SZ` of epoch seconds, in UTC --- a segment's name stem,
/// which sorts in time order whatever the zone
pub fn utc_compact(epoch: i64) -> String {
    let (y, m, d) = civil_from_days(epoch.div_euclid(86_400));
    let s = epoch.rem_euclid(86_400);
    format!("{y:04}-{m:02}-{d:02}T{:02}{:02}{:02}Z", s / 3600, s % 3600 / 60, s % 60)
}

/// a `%Y-%m-%d-%H%M%S%z` stamp as UTC epoch seconds --- for sorting stamps
/// with mixed offsets by when they happened, never as strings.
pub fn parse_stamp(stamp: &str) -> Option<i64> {
    let b = stamp.as_bytes();
    if b.len() != 22 || b[4] != b'-' || b[7] != b'-' || b[10] != b'-' || !(b[17] == b'+' || b[17] == b'-') {
        return None;
    }
    let num = |r: std::ops::Range<usize>| stamp.get(r)?.parse::<i64>().ok();
    let (y, mo, d) = (num(0..4)?, num(5..7)?, num(8..10)?);
    let (h, mi, s) = (num(11..13)?, num(13..15)?, num(15..17)?);
    let (oh, om) = (num(18..20)?, num(20..22)?);
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || s > 61 {
        return None;
    }
    let sign = if b[17] == b'-' { -1 } else { 1 };
    let local = days_from_civil(y, mo as u32, d as u32) * 86_400 + h * 3600 + mi * 60 + s;
    Some(local - sign * (oh * 3600 + om * 60))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stamps() {
        assert_eq!(parse_stamp("1970-01-01-010000+0100"), Some(0));
        assert_eq!(parse_stamp("1970-01-01-000000-0130"), Some(5400));
        assert_eq!(parse_stamp("2026-13-01-000000+0000"), None);
        let now = LocalTime::now();
        assert_eq!(parse_stamp(&now.stamp()), Some(now.epoch));
        assert_eq!(now.iso_millis().len(), 29);
    }

    #[test]
    fn utc_names() {
        assert_eq!(utc_compact(0), "1970-01-01T000000Z");
        assert_eq!(utc_compact(parse_stamp("2026-10-30-151200+1100").unwrap()), "2026-10-30T041200Z");
        assert_eq!(utc_compact(parse_stamp("2024-02-29-235959+0000").unwrap()), "2024-02-29T235959Z");
        assert_eq!(utc_compact(-1), "1969-12-31T235959Z");
        for days in [-800_000, -1, 0, 59, 60, 365, 11_016, 20_000, 2_000_000] {
            let (y, m, d) = civil_from_days(days);
            assert_eq!(days_from_civil(y, m, d), days);
        }
    }
}
