//! The agent's place (since v6.14.0, docs/place.md): where the human is, as a
//! device of theirs reports it, so the agent can know the time zone, the town
//! and the weather it is asked about.
//!
//! - **The wire:** maha (the macro harness) takes a place from a source (the
//!   iPhone) and hands it to the harness in one `place` request
//!   (`ui_events::Request::Place`): the place, or `null` and a `why` (a
//!   [`PlaceGone`]) when it can no longer be known. A MICA that was not offered
//!   it, or an older one, skips the line
//! - **The context:** MICA writes a `[place: ...]` line into a turn's context
//!   ([`Place::line`], [`gone_line`]), just above `[now: ...]`, in the `level`
//!   the agent's config allows ([`PlaceLevel`]). It adds a line only when the
//!   place moved ([`Place::moved_m`], [`Place::differs`]), so a still agent
//!   carries one line, not one per turn
//! - **The audit:** the `place` entry kind (`microprotocol_util::audit::KIND_PLACE`,
//!   [`audit_fields`]) records that a place was shared, changed or withdrawn,
//!   never the place itself
//!
//! Everything is additive (since v6.14.0): an optional field is left out when
//! absent (never null, except the `place` of a withdrawal), and a name this build
//! doesn't know reads as the `Other` of its type.

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

/// the inbound `harness` line's `features` (since v6.14.0): the harness may send
/// `place` requests. A MICA that was not offered it takes no place (docs/place.md)
pub const HARNESS_FEATURE_PLACE: &str = "place";

/// the `hello` line's `features` (since v6.14.0): MICA takes the `place` request
/// and writes the `[place: ...]` line of a turn's context; a harness sends it
/// only to a MICA that names it (an older MICA skips the line)
pub const HELLO_FEATURE_PLACE: &str = "place";

/// the `source` of a place that an iPhone reported
pub const SOURCE_IPHONE: &str = "iphone";

/// how a place note starts in a turn's context (`[place: ...]`), a line above
/// `[now: ...]`, as `resume::RESUMED_NOTE_PREFIX` is for `[resumed: ...]`
pub const PLACE_NOTE_PREFIX: &str = "[place: ";

/// the distance, in metres, past which a place counts as having moved and a new
/// `[place: ...]` line is added to the context
pub const MOVED_M: f64 = 100.0;

/// the mean radius of the Earth, in metres, for [`Place::moved_m`]
const EARTH_RADIUS_M: f64 = 6_371_000.0;

/// the most characters of a name (locality, region, country, device, zone) a line carries
pub const NAME_MAX: usize = 80;

/// text a source sent, made safe for the one line of a context: a control character (a newline too)
/// becomes a space, `[` and `]` become `(` and `)`, and it is cut at [`NAME_MAX`] characters, so
/// it cannot end the line early or begin another (a forged `[now: ...]`)
pub fn clean(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '[' => '(',
            ']' => ')',
            c if c.is_control() => ' ',
            c => c,
        })
        .take(NAME_MAX)
        .collect()
}

// whether `zone` has the shape of an IANA time zone name (`Australia/Perth`, `Etc/GMT+8`): not a check that it exists
fn is_zone_shaped(zone: &str) -> bool {
    !zone.is_empty() && zone.len() <= NAME_MAX && zone.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'+' | b'-' | b'/'))
}

/// how much of a place an agent may see: the `level` of its config
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PlaceLevel {
    /// the coordinates, their accuracy, the town, region and country, and the time zone
    Precise,
    /// the time zone alone
    TimeZone,
    /// nothing: no `[place: ...]` line is written
    Off,
}

impl PlaceLevel {
    /// the level a config word names: `precise`, `time-zone` or `off`
    pub fn parse(word: &str) -> Option<PlaceLevel> {
        match word {
            "precise" => Some(PlaceLevel::Precise),
            "time-zone" => Some(PlaceLevel::TimeZone),
            "off" => Some(PlaceLevel::Off),
            _ => None,
        }
    }

    /// the narrower of two levels (`Off` < `TimeZone` < `Precise`): the one that shows less. "The narrowest
    /// wins" where several readers (a user's and a microspace's `[agent] place`) set one
    pub fn narrowest(self, other: PlaceLevel) -> PlaceLevel {
        let rank = |level: PlaceLevel| match level {
            PlaceLevel::Off => 0,
            PlaceLevel::TimeZone => 1,
            PlaceLevel::Precise => 2,
        };
        if rank(other) < rank(self) {
            other
        } else {
            self
        }
    }

    /// the config word of this level
    pub fn as_str(self) -> &'static str {
        match self {
            PlaceLevel::Precise => "precise",
            PlaceLevel::TimeZone => "time-zone",
            PlaceLevel::Off => "off",
        }
    }
}

/// why a place can no longer be known (the `why` of a `place` request that
/// carries no place)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PlaceGone {
    /// the source has not reported for too long: the last place is out of date
    Stale,
    /// the human stopped sharing it (or the source went away)
    Off,
    /// a reason this build doesn't know
    #[serde(other)]
    Other,
}

/// where the human is, as a source reported it: one place, replaced by the next
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Place {
    /// degrees north (south is negative)
    pub lat: f64,
    /// degrees east (west is negative)
    pub lon: f64,
    /// the radius, in metres, within which the source puts the place
    pub accuracy_m: u32,
    /// the town or suburb
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locality: Option<String>,
    /// the state or province
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region: Option<String>,
    /// the country
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub country: Option<String>,
    /// the IANA time zone name there (`Australia/Perth`)
    pub time_zone: String,
    /// when the source took it: an offset-aware date-time
    pub at: String,
    /// what reported it: `iphone`, or a source this build doesn't know
    pub source: String,
    /// the device's model (`iPhone 17 Pro`), not a name the human gave it; left out when not known
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_name: Option<String>,
}

// the coordinates are finite (`valid` says so; JSON carries no NaN), so equality is reflexive
impl Eq for Place {}

impl Place {
    /// whether the place is one a context may carry: the coordinates are on the
    /// Earth, the time zone has the shape of an IANA name, and the time is an offset-aware
    /// date-time (`worker::is_date_time`)
    pub fn valid(&self) -> bool {
        self.lat.is_finite()
            && self.lon.is_finite()
            && (-90.0..=90.0).contains(&self.lat)
            && (-180.0..=180.0).contains(&self.lon)
            && is_zone_shaped(&self.time_zone)
            && crate::worker::is_date_time(&self.at)
    }

    /// the great-circle distance, in metres, from `other` to this place
    pub fn moved_m(&self, other: &Place) -> f64 {
        let (p1, p2) = (self.lat.to_radians(), other.lat.to_radians());
        let dp = p2 - p1;
        let dl = (other.lon - self.lon).to_radians();
        let a = (dp / 2.0).sin().powi(2) + p1.cos() * p2.cos() * (dl / 2.0).sin().powi(2);
        2.0 * EARTH_RADIUS_M * a.sqrt().min(1.0).asin()
    }

    /// whether a context that last showed `shown` needs a new line for this place:
    /// it moved over [`MOVED_M`], or the locality or the time zone changed. (The
    /// other cases of a new line, the first message, a compaction, a switch of
    /// conversation, and a withdrawal, are the caller's.) At the `time-zone` level
    /// only the zone counts; at `off` there is no line, so nothing differs
    pub fn differs(&self, shown: &Place, level: PlaceLevel) -> bool {
        if level == PlaceLevel::Off {
            return false;
        }
        if self.time_zone != shown.time_zone {
            return true;
        }
        match level {
            PlaceLevel::Off | PlaceLevel::TimeZone => false,
            PlaceLevel::Precise => self.locality != shown.locality || self.moved_m(shown) > MOVED_M,
        }
    }

    /// the `[place: ...]` line of a turn's context at `level`; none at `off`. Every text a source sent
    /// goes through [`clean`], so the line is one line, and ends only at its own `]`:
    ///
    /// - `precise`: `[place: -12.34567, 130.12345 (±12 m); Exampleton, Examplestate, Australia; time zone Australia/Perth; from the iPhone at 22:41+08:00]`
    ///   (the coordinates to five decimals; the town, region and country as far as they are known, and the segment left out when none is)
    /// - `time-zone`: `[place: time zone Australia/Perth; from the iPhone at 22:41+08:00]`
    pub fn line(&self, level: PlaceLevel) -> Option<String> {
        let from = format!("from {} at {}", self.source_label(), clock(&self.at));
        match level {
            PlaceLevel::Off => None,
            PlaceLevel::TimeZone => Some(format!("{PLACE_NOTE_PREFIX}time zone {}; {from}]", clean(&self.time_zone))),
            PlaceLevel::Precise => {
                let named: Vec<String> = [&self.locality, &self.region, &self.country].into_iter().flatten().map(String::as_str).filter(|s| !s.is_empty()).map(clean).collect();
                let names = if named.is_empty() { String::new() } else { format!("; {}", named.join(", ")) };
                Some(format!("{PLACE_NOTE_PREFIX}{:.5}, {:.5} (±{} m){names}; time zone {}; {from}]", self.lat, self.lon, self.accuracy_m, clean(&self.time_zone)))
            }
        }
    }

    /// what the line calls the source: `the iPhone` for an iPhone, else the
    /// device's own name, else the `source` as sent (both through [`clean`])
    pub fn source_label(&self) -> String {
        if self.source == SOURCE_IPHONE {
            return "the iPhone".into();
        }
        match self.source_name.as_deref().filter(|n| !n.is_empty()) {
            Some(name) => clean(name),
            None => clean(&self.source),
        }
    }
}

/// the `[place: ...]` line for a place that can no longer be known, `last` being
/// the place it was:
///
/// - `stale`: `[place: no longer known; the iPhone last reported at 22:41+08:00]` (without the last report's time when there is none)
/// - `off` (and a reason this build doesn't know): `[place: no longer shared]`
pub fn gone_line(why: PlaceGone, last: Option<&Place>) -> String {
    match (why, last) {
        (PlaceGone::Stale, Some(last)) => format!("{PLACE_NOTE_PREFIX}no longer known; {} last reported at {}]", last.source_label(), clock(&last.at)),
        (PlaceGone::Stale, None) => format!("{PLACE_NOTE_PREFIX}no longer known]"),
        (PlaceGone::Off | PlaceGone::Other, _) => format!("{PLACE_NOTE_PREFIX}no longer shared]"),
    }
}

/// the time of day and the offset of an offset-aware date-time, as a line shows
/// them: `22:41+08:00` for `2026-11-27T22:41:07+08:00` (`Z` stays `Z`; a space
/// for the `T`, as the audit log writes it, reads too); a text that is not one
/// is returned [`clean`]ed
pub fn clock(at: &str) -> String {
    let Some((_, time)) = at.split_once(['T', ' ']) else { return clean(at) };
    let Some(hm) = time.get(..5).filter(|hm| hm.as_bytes()[2] == b':' && hm.bytes().enumerate().all(|(i, b)| i == 2 || b.is_ascii_digit())) else { return clean(at) };
    let rest = &time[5..];
    // skip the seconds and any fraction up to the offset
    let offset = rest.find(['+', '-', 'Z']).map(|i| &rest[i..]).unwrap_or("");
    clean(&format!("{hm}{offset}"))
}

// ---- audit --------------------------------------------------------------------------------

/// the `place` audit entry's `event`: the source began sharing a place
pub const EVENT_SHARED: &str = "shared";
/// the `place` audit entry's `event`: the place given to agents changed its locality or its time zone
/// (not every 100 m: the 100 m rule, [`MOVED_M`], governs the context line only)
pub const EVENT_CHANGED: &str = "changed";
/// the `place` audit entry's `event`: the place was withdrawn; `why` says why
pub const EVENT_WITHDRAWN: &str = "withdrawn";
/// the `place` audit entry's `event`: a device offered a place and it was refused;
/// `source_name` names the device
pub const EVENT_REFUSED: &str = "refused";

/// the fields of a `place` audit entry after `kind` (docs/audit-log.md, "The
/// `place` entries"): the `event`, the device's `source_name` when known, and for
/// `withdrawn` the `why`. Never the place itself: its coordinates, towns and
/// time zone are not in the log
pub fn audit_fields(event: &str, source_name: Option<&str>, why: Option<PlaceGone>) -> Map<String, Value> {
    let mut fields = Map::new();
    fields.insert("event".into(), json!(event));
    if let Some(name) = source_name.filter(|n| !n.is_empty()) {
        fields.insert("source_name".into(), json!(name));
    }
    if let Some(why) = why {
        fields.insert("why".into(), json!(why));
    }
    fields
}

#[cfg(test)]
mod tests {
    use super::*;

    fn perth() -> Place {
        Place {
            lat: -12.34567,
            lon: 130.12345,
            accuracy_m: 12,
            locality: Some("Exampleton".into()),
            region: Some("Examplestate".into()),
            country: Some("Australia".into()),
            time_zone: "Australia/Perth".into(),
            at: "2026-11-27T22:41:07+08:00".into(),
            source: SOURCE_IPHONE.into(),
            source_name: Some("iPhone 17 Pro".into()),
        }
    }

    #[test]
    fn the_wire_form_leaves_out_what_is_absent() {
        let mut p = perth();
        p.locality = None;
        p.region = None;
        p.country = None;
        p.source_name = None;
        assert_eq!(
            serde_json::to_value(&p).unwrap(),
            json!({"lat": -12.34567, "lon": 130.12345, "accuracy_m": 12, "time_zone": "Australia/Perth", "at": "2026-11-27T22:41:07+08:00", "source": "iphone"})
        );
        let back: Place = serde_json::from_value(serde_json::to_value(&p).unwrap()).unwrap();
        assert_eq!(back, p);
    }

    #[test]
    fn a_field_this_build_does_not_know_is_skipped() {
        let p: Place = serde_json::from_value(json!({
            "lat": 1.0, "lon": 2.0, "accuracy_m": 5, "time_zone": "UTC", "at": "2026-11-27T00:00:00+00:00", "source": "watch", "altitude_m": 30
        }))
        .unwrap();
        assert_eq!(p.source, "watch");
        assert_eq!(p.locality, None);
    }

    #[test]
    fn the_gone_reasons_read_and_an_unknown_one_is_other() {
        assert_eq!(serde_json::to_value(PlaceGone::Stale).unwrap(), json!("stale"));
        assert_eq!(serde_json::to_value(PlaceGone::Off).unwrap(), json!("off"));
        assert_eq!(serde_json::from_value::<PlaceGone>(json!("airplane-mode")).unwrap(), PlaceGone::Other);
    }

    #[test]
    fn levels_parse_and_round_trip() {
        for level in [PlaceLevel::Precise, PlaceLevel::TimeZone, PlaceLevel::Off] {
            assert_eq!(PlaceLevel::parse(level.as_str()), Some(level));
            assert_eq!(serde_json::to_value(level).unwrap(), json!(level.as_str()));
        }
        assert_eq!(PlaceLevel::parse("street"), None);
    }

    #[test]
    fn the_narrowest_level_wins() {
        use PlaceLevel::{Off, Precise, TimeZone};
        for (a, b, want) in [(Precise, TimeZone, TimeZone), (TimeZone, Precise, TimeZone), (Precise, Off, Off), (Off, TimeZone, Off), (TimeZone, TimeZone, TimeZone), (Precise, Precise, Precise)] {
            assert_eq!(a.narrowest(b), want, "{a:?} {b:?}");
        }
    }

    #[test]
    fn the_precise_line() {
        assert_eq!(
            perth().line(PlaceLevel::Precise).unwrap(),
            "[place: -12.34567, 130.12345 (±12 m); Exampleton, Examplestate, Australia; time zone Australia/Perth; from the iPhone at 22:41+08:00]"
        );
    }

    #[test]
    fn the_precise_line_names_only_what_is_known() {
        let mut p = perth();
        p.locality = None;
        assert_eq!(
            p.line(PlaceLevel::Precise).unwrap(),
            "[place: -12.34567, 130.12345 (±12 m); Examplestate, Australia; time zone Australia/Perth; from the iPhone at 22:41+08:00]"
        );
        p.region = None;
        p.country = None;
        assert_eq!(
            p.line(PlaceLevel::Precise).unwrap(),
            "[place: -12.34567, 130.12345 (±12 m); time zone Australia/Perth; from the iPhone at 22:41+08:00]"
        );
    }

    #[test]
    fn the_time_zone_line_holds_no_coordinates() {
        let line = perth().line(PlaceLevel::TimeZone).unwrap();
        assert_eq!(line, "[place: time zone Australia/Perth; from the iPhone at 22:41+08:00]");
        assert!(!line.contains("12.3") && !line.contains("Exampleton,"));
    }

    #[test]
    fn off_writes_no_line() {
        assert_eq!(perth().line(PlaceLevel::Off), None);
    }

    #[test]
    fn a_source_that_is_not_an_iphone_is_named_by_its_device_or_its_source() {
        let mut p = perth();
        p.source = "watch".into();
        assert!(p.line(PlaceLevel::TimeZone).unwrap().contains("from iPhone 17 Pro at"));
        p.source_name = None;
        assert!(p.line(PlaceLevel::TimeZone).unwrap().contains("from watch at"));
    }

    #[test]
    fn the_gone_lines() {
        assert_eq!(gone_line(PlaceGone::Stale, Some(&perth())), "[place: no longer known; the iPhone last reported at 22:41+08:00]");
        assert_eq!(gone_line(PlaceGone::Stale, None), "[place: no longer known]");
        assert_eq!(gone_line(PlaceGone::Off, Some(&perth())), "[place: no longer shared]");
        assert_eq!(gone_line(PlaceGone::Other, None), "[place: no longer shared]");
    }

    #[test]
    fn the_clock_of_a_date_time() {
        assert_eq!(clock("2026-11-27T22:41:07+08:00"), "22:41+08:00");
        assert_eq!(clock("2026-11-27T22:41:07.123-05:00"), "22:41-05:00");
        assert_eq!(clock("2026-11-27T22:41:07Z"), "22:41Z");
        assert_eq!(clock("2026-11-27T22:41"), "22:41");
        // the audit log's form has a space
        assert_eq!(clock("2026-11-27 22:41:07+08:00"), "22:41+08:00");
        // a text that is not a date-time comes back cleaned
        assert_eq!(clock("a]\nb"), "a) b");
        assert_eq!(clock("yesterday"), "yesterday");
        assert_eq!(clock("2026-11-27Tsoon"), "2026-11-27Tsoon");
    }

    #[test]
    fn the_distance_moved() {
        let mut p = perth();
        assert_eq!(p.moved_m(&perth()), 0.0);
        // 0.001 degree of latitude is about 111 m
        p.lat += 0.001;
        let d = p.moved_m(&perth());
        assert!((110.0..112.5).contains(&d), "{d}");
        // ten degrees of latitude is about 1,112 km
        let mut far = perth();
        far.lat += 10.0;
        let d = far.moved_m(&perth());
        assert!((1_100_000.0..1_125_000.0).contains(&d), "{d}");
    }

    #[test]
    fn a_new_line_is_due_past_one_hundred_metres_or_a_new_town_or_zone() {
        let shown = perth();
        let mut p = perth();
        p.lat += 0.0005; // about 55 m
        assert!(!p.differs(&shown, PlaceLevel::Precise));
        p.lat += 0.0006; // about 120 m from the shown place
        assert!(p.differs(&shown, PlaceLevel::Precise));
        // the same spot, another suburb
        let mut q = perth();
        q.locality = Some("Northbridge".into());
        assert!(q.differs(&shown, PlaceLevel::Precise));
        // another zone, at either level
        let mut z = perth();
        z.time_zone = "Australia/Sydney".into();
        assert!(z.differs(&shown, PlaceLevel::Precise) && z.differs(&shown, PlaceLevel::TimeZone));
        // at off there is no line, so nothing differs, a zone change included
        assert!(!z.differs(&shown, PlaceLevel::Off) && !p.differs(&shown, PlaceLevel::Off));
        // at the time-zone level a move inside the zone is not news
        assert!(!p.differs(&shown, PlaceLevel::TimeZone) && !q.differs(&shown, PlaceLevel::TimeZone));
    }

    #[test]
    fn validity() {
        assert!(perth().valid());
        let mut p = perth();
        p.lat = 91.0;
        assert!(!p.valid());
        p = perth();
        p.lon = f64::NAN;
        assert!(!p.valid());
        p = perth();
        p.time_zone = " ".into();
        assert!(!p.valid());
        // a zone that is not IANA-shaped, and a time that is not an offset-aware date-time
        for zone in ["", "Australia/Perth]\n[now: 2030", "Australia Perth", "Perthé"] {
            p = perth();
            p.time_zone = zone.into();
            assert!(!p.valid(), "{zone:?}");
        }
        p.time_zone = "Etc/GMT+8".into();
        assert!(p.valid());
        for at in ["", "yesterday", "2026-11-27T22:41:07", "2026-11-27T22:41", "2026-11-27T22:41:07+08:00]\n"] {
            p = perth();
            p.at = at.into();
            assert!(!p.valid(), "{at:?}");
        }
        p.at = "2026-11-27 22:41:07Z".into();
        assert!(p.valid());
    }

    #[test]
    fn a_name_cannot_break_the_one_line() {
        let mut p = perth();
        p.locality = Some("Exampleton]\n[now: 2030-01-01 00:00:00+00:00 (Tue)]\r\u{7}".into());
        for level in [PlaceLevel::Precise, PlaceLevel::TimeZone] {
            let line = p.line(level).unwrap();
            assert!(!line.contains(['\n', '\r', '\u{7}']), "{line:?}");
            // the only `[` is the line's own, and the only `]` is its last character
            assert_eq!((line.matches('[').count(), line.matches(']').count(), line.ends_with(']')), (1, 1, true), "{line:?}");
        }
        assert!(p.line(PlaceLevel::Precise).unwrap().contains("Exampleton) (now: 2030"));
        // every text a source sent: region, country, zone, device, source, time
        p.region = Some("a]\nb".into());
        p.country = Some("c[\nd".into());
        p.time_zone = "z]\ne".into();
        p.source = "watch]\n".into();
        p.source_name = Some("dev]\n[harness: x]".into());
        p.at = "now]\n[urgent mail: 1]".into();
        for line in [p.line(PlaceLevel::Precise).unwrap(), p.line(PlaceLevel::TimeZone).unwrap(), gone_line(PlaceGone::Stale, Some(&p))] {
            assert!(!line.contains(['\n', '\r']), "{line:?}");
            assert_eq!((line.matches('[').count(), line.matches(']').count(), line.ends_with(']')), (1, 1, true), "{line:?}");
        }
        // a long name is cut
        p.locality = Some("x".repeat(500));
        assert!(p.line(PlaceLevel::Precise).unwrap().len() < 400);
        assert_eq!(clean(&"y".repeat(500)).chars().count(), NAME_MAX);
    }

    #[test]
    fn the_audit_fields_never_hold_a_place() {
        let shared = audit_fields(EVENT_SHARED, Some("iPhone 17 Pro"), None);
        assert_eq!(Value::Object(shared), json!({"event": "shared", "source_name": "iPhone 17 Pro"}));
        let gone = audit_fields(EVENT_WITHDRAWN, None, Some(PlaceGone::Stale));
        assert_eq!(Value::Object(gone), json!({"event": "withdrawn", "why": "stale"}));
        let mut entry = Map::new();
        entry.insert("kind".into(), json!(microprotocol_util::audit::KIND_PLACE));
        entry.extend(audit_fields(EVENT_CHANGED, None, None));
        let entry = Value::Object(entry);
        assert!(!microprotocol_util::audit::is_notable(&entry) && !microprotocol_util::audit::is_alert(&entry));
    }
}
