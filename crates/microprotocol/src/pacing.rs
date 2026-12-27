//! Pacing the agents to the quota left (since v6.16.0, docs/pacing.md; the design is
//! fx-agents-arch's `docs/2026-11-28-pace-to-quota-design.md`): what the macro
//! harness's pacer tells its clients, and what a client or an agent tells it.
//!
//! - **The state:** the `pacing` event ([`Pacing`], `ui_events::Event::Pacing`), a
//!   last-value event from the macro harness to every client: the policy, an
//!   override and its end, the speed, the slots, how many are in use, why, and each
//!   window's target
//! - **The held row:** an `idle` agent, or a `limited` one whose window limit has passed, whose
//!   next harness-started line waits for a slot carries `held: "pace"` in its summary (`agents::SummaryFields::held`,
//!   [`Held`]); never a new state word, so an older app does not show the row as ended
//! - **The input:** `pacing-set` ([`PacingSet`]), from a client, or from a MICA's
//!   `set-pacing` tool as `ui_events::Event::PacingSet`; MICA's is answered with
//!   `ui_events::Request::PacingAnswer`. The macro harness decides who may; the
//!   pacer, the calculation and the files are its own, never in this crate
//!
//! Everything is additive: an optional field is left out when absent, and a name
//! this build doesn't know reads as the `Other` of its type. A fraction is a JSON
//! number, as in `usage-limits`.

use serde::{Deserialize, Serialize};

/// the inbound `harness` line's `features`: the macro harness takes `pacing-set` from a MICA
/// (`ui_events::Event::PacingSet`) and answers it. A MICA that was not offered it offers no
/// `set-pacing` tool
pub const HARNESS_FEATURE_PACING: &str = "pacing";

/// what the pacer does by default, and what an override sets
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Policy {
    /// spend each window's allowance, less the reserve, by its reset
    Finish,
    /// at most one slot, helpers held
    Economy,
    /// `max_slots` until a window's budget is gone
    Maximum,
    /// the pacer shows its calculation and holds nothing (the limited state still holds)
    Off,
    /// a policy this build doesn't know
    #[default]
    #[serde(other)]
    Other,
}

impl Policy {
    /// whether a client may ask for it: every name but one this build doesn't know
    pub fn is_known(self) -> bool {
        self != Policy::Other
    }
}

/// how fast the pacer lets the agents go, as the apps word it (`On course`, `Slowing`, `Stopped`, ...)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Speed {
    /// the slots follow the figures and are enough for the agents working
    OnCourse,
    /// fewer slots than before, or than there are agents who want one
    Slowing,
    /// no slot: a window's reserve is reached, or its credit rule stops it
    Stopped,
    /// `max_slots`: the policy or an override, or a reset near with much left
    Maximum,
    /// one slot: the `economy` policy
    Economy,
    /// a speed this build doesn't know
    #[default]
    #[serde(other)]
    Other,
}

/// why the speed is what it is
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Reason {
    /// a window's figures set it: `limiting_window` names the window
    Window,
    /// a window's budget less the reserve is gone: stopped until it resets
    Reserve,
    /// a window is rejected and the credit rule allows nothing more today
    Credit,
    /// the policy decides it (`economy`, `maximum`, `off`)
    Policy,
    /// an override decides it
    Override,
    /// no trusted rate yet (a start with no samples, a relaunch, a flat figure)
    Learning,
    /// no figures at all (an API provider): the fixed `api_slots`
    Api,
    /// a reason this build doesn't know
    #[default]
    #[serde(other)]
    Other,
}

/// why the pacer's Claude account changed (since v7.17.0)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SwitchWhy {
    /// the account's window was spent
    Spent,
    /// a window of the account it moved to was lifted
    Lifted,
    /// the `--claude-account` run that would switch failed: the active account is unchanged
    Failed,
    /// every listed account is spent: there is nowhere to go
    AllSpent,
    /// The human chose the account himself
    Pinned,
    /// a value this build doesn't know
    #[default]
    #[serde(other)]
    Unknown,
}

/// a change of Claude account, or an attempt at one (since v7.17.0); `from` and `to` are untrusted
/// text, to cap and strip as an `account` name is; `from` is the active account, and `to` is the one
/// moved to, or tried for `failed`, or empty for `all-spent`
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct AccountSwitch {
    /// the account it left (its name in `[pacing] accounts`); empty when unknown
    #[serde(default)]
    pub from: String,
    /// the account it moved to; empty when unknown
    #[serde(default)]
    pub to: String,
    /// why
    #[serde(default)]
    pub why: SwitchWhy,
}

/// an override: a policy for a while, set by someone
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Override {
    /// the policy it applies
    #[serde(default)]
    pub policy: Policy,
    /// when it ends, epoch seconds: the pacer falls back to its policy then
    #[serde(default)]
    pub until: i64,
    /// who set it: the human's marker ([`STARTER_FELIX`](crate::agents::STARTER_FELIX)), or an agent's address
    #[serde(default)]
    pub by: String,
}

/// one window's target: where the pacer is steering it
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Target {
    /// the window: `five_hour` or `seven_day` (`ui_events::UsageWindow::name`)
    pub name: String,
    /// the share to end the window at, 0 to 1: `1 - reserve`; a client draws a line from now to it at the reset
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<serde_json::Number>,
    /// the share it is expected to reach at its reset at the present rate, 0 to 1 (absent while the rate is not trusted)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub projected: Option<serde_json::Number>,
    /// when it resets, epoch seconds
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resets_at: Option<i64>,
    /// the slots this window alone allows (the least over the windows is `Pacing::slots`)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slots: Option<u32>,
    /// why this window gives the slots it does (since v6.21.0): `window` (its figures), `reserve`,
    /// `credit` or `learning`; absent from an older harness
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<Reason>,
}

impl Target {
    /// the target, 0 to 1
    pub fn target_fraction(&self) -> Option<f64> {
        self.target.as_ref().and_then(serde_json::Number::as_f64)
    }

    /// the projected share at the reset, 0 to 1
    pub fn projected_fraction(&self) -> Option<f64> {
        self.projected.as_ref().and_then(serde_json::Number::as_f64)
    }
}

/// `pacing`: the pacer's state, a last-value event from the macro harness to every client; sent
/// at each change of speed, slots, in use, policy or override, and replayed to a client that
/// attaches later. MICA never sends it
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pacing {
    /// the policy chosen (the default of the macrospace, as changed in the apps)
    #[serde(default)]
    pub policy: Policy,
    /// the override in force, with its end; absent when there is none
    #[serde(default, rename = "override", skip_serializing_if = "Option::is_none")]
    pub r#override: Option<Override>,
    /// how fast the agents go
    #[serde(default)]
    pub speed: Speed,
    /// the turns that may run at once now (0 stops new ones)
    #[serde(default)]
    pub slots: u32,
    /// the agents in a turn now
    #[serde(default)]
    pub in_use: u32,
    /// why
    #[serde(default)]
    pub reason: Reason,
    /// the window that sets the slots (`five_hour`, `seven_day`), when one does
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limiting_window: Option<String>,
    /// each window's target, in the order of the usage figures (empty when there are none)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub windows: Vec<Target>,
    /// when the pacer worked it out, epoch seconds
    #[serde(default)]
    pub observed_at: i64,
    /// the config's limit on slots (since v6.21.0)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_slots: Option<u32>,
    /// the fixed slots of an API provider, which has no figures (since v6.21.0)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_slots: Option<u32>,
    /// the agents waiting for a slot: held, or granted and not yet in a turn, so it can exceed
    /// the number of held rows (since v6.21.0)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wanting: Option<u32>,
    /// the share kept back, 0 to 1 (since v6.21.0)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reserve: Option<serde_json::Number>,
    /// the credit rule's allowance per day, in major units of the usage-spend currency (since v6.21.0)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credit_per_day: Option<serde_json::Number>,
    /// the extra-usage spend since the local day began, in major units of the same currency (since v6.21.0)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spent_today: Option<serde_json::Number>,
    /// the last change of Claude account, kept until the next one (since v7.17.0)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_switch: Option<AccountSwitch>,
}

impl Pacing {
    /// the policy in force now: the override's while it lasts, else the policy chosen
    pub fn effective_policy(&self) -> Policy {
        self.r#override.as_ref().map_or(self.policy, |o| o.policy)
    }

    /// the reserve, 0 to 1
    pub fn reserve_fraction(&self) -> Option<f64> {
        self.reserve.as_ref().and_then(serde_json::Number::as_f64)
    }

    /// the credit allowance per day, in major units
    pub fn credit_per_day_major(&self) -> Option<f64> {
        self.credit_per_day.as_ref().and_then(serde_json::Number::as_f64)
    }

    /// the spend since the local day began, in major units
    pub fn spent_today_major(&self) -> Option<f64> {
        self.spent_today.as_ref().and_then(serde_json::Number::as_f64)
    }

    /// whether the pacer holds the start of a turn at all: not under `off`
    pub fn holds(&self) -> bool {
        self.effective_policy() != Policy::Off
    }
}

/// what `agents::SummaryFields::held` says: why an `idle` agent's (or a `limited` one's, once its window limit has passed) next harness-started line waits
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Held {
    /// no free slot: it goes when the pacer grants one
    Pace,
    /// a reason this build doesn't know
    #[default]
    #[serde(other)]
    Other,
}

/// how long an override lasts
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Length {
    /// 30 minutes
    #[serde(rename = "30m")]
    Minutes30,
    /// 1 hour
    #[serde(rename = "1h")]
    Hour1,
    /// until the next reset of the 5-hour window (the default)
    #[default]
    #[serde(rename = "reset")]
    UntilReset,
    /// a length this build doesn't know: [`Change::check`] refuses it
    #[serde(other)]
    Other,
}

/// what a `pacing-set` changes: one of three forms, and nothing else. It reads leniently, so
/// that a MICA's `ui` line always yields its `req` and the macro harness can answer it: what
/// is not one known form reads as [`Change::Other`], or carries an `Other` policy or length,
/// and [`Change::check`] is the strict test
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// choose the policy (kept, and the default from then on)
    Policy(Policy),
    /// an override: a policy for a while
    Override { policy: Policy, length: Length },
    /// end the override now: back to the policy
    Back,
    /// none, or more than one, of the three forms: nothing to apply; it is written as `{}`
    Other,
}

impl Change {
    /// whether this is one of the three forms, with every name known: `Err` is a line for the
    /// model (a `pacing-answer`'s `detail`) or the log. The client's `pacing-set` is refused
    /// at decode by it
    pub fn check(&self) -> Result<(), String> {
        let policy = |policy: Policy| if policy.is_known() { Ok(()) } else { Err("pacing-set names a policy this build doesn't know".to_string()) };
        match *self {
            Change::Policy(p) => policy(p),
            Change::Override { policy: p, length } => {
                policy(p)?;
                if length == Length::Other { Err("pacing-set names a length this build doesn't know (30m, 1h or reset)".to_string()) } else { Ok(()) }
            }
            Change::Back => Ok(()),
            Change::Other => Err("pacing-set takes exactly one of policy, override (with for) or back:true".to_string()),
        }
    }
}

/// `Change` as the wire has it: `{"policy":"finish"}`, `{"override":"maximum","for":"1h"}` or
/// `{"back":true}`; a field it doesn't know is ignored
#[derive(Serialize, Deserialize)]
struct ChangeWire {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    policy: Option<Policy>,
    #[serde(default, rename = "override", skip_serializing_if = "Option::is_none")]
    override_policy: Option<Policy>,
    #[serde(default, rename = "for", skip_serializing_if = "Option::is_none")]
    length: Option<Length>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    back: Option<bool>,
}

impl From<ChangeWire> for Change {
    fn from(wire: ChangeWire) -> Change {
        match (wire.policy, wire.override_policy, wire.back.unwrap_or(false)) {
            (Some(policy), None, false) if wire.length.is_none() => Change::Policy(policy),
            (None, Some(policy), false) => Change::Override { policy, length: wire.length.unwrap_or_default() },
            (None, None, true) if wire.length.is_none() => Change::Back,
            _ => Change::Other,
        }
    }
}

impl From<&Change> for ChangeWire {
    fn from(change: &Change) -> ChangeWire {
        match *change {
            Change::Policy(policy) => ChangeWire { policy: Some(policy), override_policy: None, length: None, back: None },
            Change::Override { policy, length } => ChangeWire { policy: None, override_policy: Some(policy), length: Some(length), back: None },
            Change::Back => ChangeWire { policy: None, override_policy: None, length: None, back: Some(true) },
            Change::Other => ChangeWire { policy: None, override_policy: None, length: None, back: None },
        }
    }
}

impl Serialize for Change {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        ChangeWire::from(self).serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Change {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Change, D::Error> {
        Ok(Change::from(ChangeWire::deserialize(deserializer)?))
    }
}

/// the client's `pacing-set` has no answer, so a bad one is refused at decode
fn strict<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Change, D::Error> {
    let change = Change::deserialize(deserializer)?;
    change.check().map_err(serde::de::Error::custom)?;
    Ok(change)
}

/// the harness protocol request `{"type":"pacing-set", ...}`, a client to the macro harness: change
/// the policy or the override. It has no answer: the new state follows as a `pacing` event. The macro
/// harness takes it from an app client, never from an agent's shell. It decodes strictly
/// ([`Change::check`]); a MICA's `ui_events::Event::PacingSet` decodes leniently and is
/// answered. The two differ only by that and by the `req`
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename = "pacing-set")]
pub struct PacingSet {
    #[serde(flatten, deserialize_with = "strict")]
    pub change: Change,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(line: &str) -> Result<PacingSet, serde_json::Error> {
        serde_json::from_str(line)
    }

    #[test]
    fn the_names_are_the_documented_ones() {
        let s = |v: &dyn erased::Name| v.name();
        assert_eq!(s(&Policy::Finish), "finish");
        assert_eq!(s(&Policy::Economy), "economy");
        assert_eq!(s(&Policy::Maximum), "maximum");
        assert_eq!(s(&Policy::Off), "off");
        assert_eq!(s(&Speed::OnCourse), "on-course");
        assert_eq!(s(&Speed::Slowing), "slowing");
        assert_eq!(s(&Speed::Stopped), "stopped");
        assert_eq!(s(&Reason::Window), "window");
        assert_eq!(s(&Reason::Reserve), "reserve");
        assert_eq!(s(&Reason::Learning), "learning");
        assert_eq!(s(&Held::Pace), "pace");
        assert_eq!(s(&Length::Minutes30), "30m");
        assert_eq!(s(&Length::Hour1), "1h");
        assert_eq!(s(&Length::UntilReset), "reset");
    }

    #[test]
    fn a_change_reads_leniently_and_check_is_the_strict_test() {
        let read = |json: &str| serde_json::from_str::<Change>(json).unwrap();
        assert_eq!(read(r#"{"policy":"turbo"}"#), Change::Policy(Policy::Other));
        assert_eq!(read(r#"{"override":"maximum","for":"2h"}"#), Change::Override { policy: Policy::Maximum, length: Length::Other });
        assert_eq!(read(r#"{"policy":"finish","back":true}"#), Change::Other);
        assert_eq!(read("{}"), Change::Other);
        assert!(read(r#"{"policy":"turbo"}"#).check().unwrap_err().contains("policy"));
        assert!(read(r#"{"override":"maximum","for":"2h"}"#).check().unwrap_err().contains("length"));
        assert!(read("{}").check().is_err());
        assert!(read(r#"{"override":"maximum","for":"1h"}"#).check().is_ok());
        assert_eq!(serde_json::to_string(&Change::Other).unwrap(), "{}");
    }

    /// the serde name of a unit variant, for the table above
    mod erased {
        pub trait Name {
            fn name(&self) -> String;
        }
        impl<T: serde::Serialize> Name for T {
            fn name(&self) -> String {
                serde_json::to_value(self).unwrap().as_str().unwrap().to_string()
            }
        }
    }

    #[test]
    fn a_name_this_build_doesnt_know_reads_as_other() {
        assert_eq!(serde_json::from_str::<Policy>("\"turbo\"").unwrap(), Policy::Other);
        assert_eq!(serde_json::from_str::<Speed>("\"crawl\"").unwrap(), Speed::Other);
        assert_eq!(serde_json::from_str::<Reason>("\"moon\"").unwrap(), Reason::Other);
        assert_eq!(serde_json::from_str::<Held>("\"mood\"").unwrap(), Held::Other);
    }

    #[test]
    fn the_three_forms_of_pacing_set_round_trip() {
        let cases = [
            (r#"{"type":"pacing-set","policy":"finish"}"#, Change::Policy(Policy::Finish)),
            (r#"{"type":"pacing-set","override":"maximum","for":"1h"}"#, Change::Override { policy: Policy::Maximum, length: Length::Hour1 }),
            (r#"{"type":"pacing-set","back":true}"#, Change::Back),
        ];
        for (line, change) in cases {
            let set = decode(line).unwrap();
            assert_eq!(set.change, change, "{line}");
            assert_eq!(serde_json::to_string(&set).unwrap(), line);
        }
    }

    #[test]
    fn an_override_with_no_length_lasts_until_the_reset() {
        let set = decode(r#"{"type":"pacing-set","override":"economy"}"#).unwrap();
        assert_eq!(set.change, Change::Override { policy: Policy::Economy, length: Length::UntilReset });
        // written whole, so a reader needn't know the default
        assert_eq!(serde_json::to_string(&set).unwrap(), r#"{"type":"pacing-set","override":"economy","for":"reset"}"#);
    }

    #[test]
    fn a_pacing_set_that_is_not_exactly_one_form_is_refused() {
        for line in [
            r#"{"type":"pacing-set"}"#,
            r#"{"type":"pacing-set","back":false}"#,
            r#"{"type":"pacing-set","policy":"finish","override":"maximum"}"#,
            r#"{"type":"pacing-set","policy":"finish","back":true}"#,
            r#"{"type":"pacing-set","policy":"finish","for":"1h"}"#,
            r#"{"type":"pacing-set","back":true,"for":"1h"}"#,
            r#"{"type":"pacing-set","override":"maximum","back":true}"#,
            r#"{"type":"pacing-set","policy":"turbo"}"#,
            r#"{"type":"pacing-set","override":"other"}"#,
            r#"{"type":"pacing-set","override":"maximum","for":"2h"}"#,
        ] {
            assert!(decode(line).is_err(), "{line}");
        }
    }

    #[test]
    fn a_field_it_doesnt_know_is_ignored() {
        let set = decode(r#"{"type":"pacing-set","policy":"off","extra":1}"#).unwrap();
        assert_eq!(set.change, Change::Policy(Policy::Off));
    }

    #[test]
    fn the_state_leaves_out_what_is_absent_and_keeps_the_fractions_as_given() {
        let line = r#"{"policy":"finish","override":{"policy":"maximum","until":1794402600,"by":"felix"},"speed":"maximum","slots":8,"in_use":4,"reason":"override","limiting_window":"five_hour","windows":[{"name":"five_hour","target":0.9,"projected":0.87,"resets_at":1794402600,"slots":6},{"name":"seven_day","target":0.9}],"observed_at":1794390000}"#;
        let pacing: Pacing = serde_json::from_str(line).unwrap();
        assert_eq!(pacing.effective_policy(), Policy::Maximum);
        assert!(pacing.holds());
        assert_eq!(pacing.windows[0].target_fraction(), Some(0.9));
        assert_eq!(pacing.windows[0].projected_fraction(), Some(0.87));
        assert_eq!(pacing.windows[1].projected_fraction(), None);
        assert_eq!(serde_json::to_string(&pacing).unwrap(), line);
        let bare = Pacing { policy: Policy::Off, speed: Speed::OnCourse, reason: Reason::Policy, observed_at: 5, ..Pacing::default() };
        assert_eq!(serde_json::to_string(&bare).unwrap(), r#"{"policy":"off","speed":"on-course","slots":0,"in_use":0,"reason":"policy","observed_at":5}"#);
        assert!(!bare.holds());
    }

    #[test]
    fn an_account_switch_round_trips_and_an_unknown_why_reads_as_unknown() {
        let line = r#"{"policy":"finish","speed":"on-course","slots":2,"in_use":1,"reason":"window","observed_at":7,"account_switch":{"from":"a","to":"b","why":"all-spent"}}"#;
        let pacing: Pacing = serde_json::from_str(line).unwrap();
        let switch = pacing.account_switch.clone().unwrap();
        assert_eq!((switch.from.as_str(), switch.to.as_str(), switch.why), ("a", "b", SwitchWhy::AllSpent));
        assert_eq!(serde_json::to_string(&pacing).unwrap(), line);
        for (name, why) in [("spent", SwitchWhy::Spent), ("lifted", SwitchWhy::Lifted), ("failed", SwitchWhy::Failed), ("pinned", SwitchWhy::Pinned)] {
            let one: AccountSwitch = serde_json::from_str(&format!(r#"{{"from":"a","to":"b","why":"{name}"}}"#)).unwrap();
            assert_eq!(one.why, why);
        }
        let newer: Pacing = serde_json::from_str(r#"{"account_switch":{"from":"a","to":"b","why":"quota-moon"}}"#).unwrap();
        assert_eq!(newer.account_switch.unwrap().why, SwitchWhy::Unknown);
        let bad: Pacing = serde_json::from_str(r#"{"account_switch":{"from":"a"}}"#).unwrap();
        assert_eq!(bad.account_switch.unwrap().to, "");
    }

    #[test]
    fn a_state_missing_fields_still_reads() {
        let pacing: Pacing = serde_json::from_str("{}").unwrap();
        assert_eq!((pacing.policy, pacing.speed, pacing.reason, pacing.slots), (Policy::Other, Speed::Other, Reason::Other, 0));
        let newer: Pacing = serde_json::from_str(r#"{"policy":"finish","speed":"on-course","slots":2,"in_use":1,"reason":"window","spend":{"a":1}}"#).unwrap();
        assert_eq!(newer.slots, 2);
    }
}
