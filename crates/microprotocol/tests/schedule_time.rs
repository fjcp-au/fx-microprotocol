//! when a schedule is due: the time maths, moved here from maha's `macroharness-prompts`, with its
//! tests (docs/scheduled-prompts.md, "Reminders")

use microprotocol::scheduled_prompt::{
    decide, first_due, format_in, format_time, next_after, next_calendar, parse_time, CalendarRule, Due, Schedule, Zone,
};

/// Melbourne in 2026: AEDT (+11:00) until 5 April 03:00, then AEST (+10:00)
/// until 4 October 02:00, then AEDT again
struct Melbourne;

/// 2026-04-05T03:00:00+11:00, when the clocks go back an hour
const AUTUMN: i64 = 1_775_318_400;
/// 2026-10-04T02:00:00+10:00, when they go forward an hour
const SPRING: i64 = 1_791_043_200;

impl Zone for Melbourne {
    fn offset_at(&self, epoch: i64) -> i64 {
        if (AUTUMN..SPRING).contains(&epoch) { 36_000 } else { 39_600 }
    }
}

fn at(text: &str) -> i64 {
    parse_time(text).unwrap_or_else(|| panic!("{text} parses"))
}

fn local(epoch: i64) -> String {
    format_in(epoch, &Melbourne)
}

fn every(interval: &str) -> Schedule {
    Schedule { every: Some(interval.into()), ..Schedule::default() }
}

fn calendar(rule: &str) -> Schedule {
    Schedule { calendar: Some(rule.into()), ..Schedule::default() }
}

fn rule(text: &str) -> CalendarRule {
    CalendarRule::parse(text).expect("a rule")
}

#[test]
fn the_daylight_saving_changes_are_where_the_fake_zone_says() {
    assert_eq!(at("2026-04-05T03:00:00+11:00"), AUTUMN);
    assert_eq!(at("2026-10-04T02:00:00+10:00"), SPRING);
}

#[test]
fn a_date_time_parses_with_its_offset_and_formats_back() {
    let t = at("2026-11-27T18:00:00+11:00");
    assert_eq!(t, at("2026-11-27T07:00:00Z"));
    assert_eq!(t, at("2026-11-27 07:00:00+00:00"));
    assert_eq!(format_time(t, 39_600), "2026-11-27T18:00:00+11:00");
    assert_eq!(format_time(t, -18_000), "2026-11-27T02:00:00-05:00");
    assert_eq!(format_time(t, 19_800), "2026-11-27T12:30:00+05:30");
    assert_eq!(parse_time("2026-02-31T09:00:00+11:00"), None, "no such day");
    assert_eq!(parse_time("2026-11-27T18:00:00"), None, "no offset");
}

#[test]
fn a_calendar_rule_runs_on_its_days_at_its_time() {
    // Wednesday 2 December 2026, 10:00: today's 09:00 has gone
    let after = at("2026-12-02T10:00:00+11:00");
    let next = next_calendar(rule("daily 09:00"), after, &Melbourne);
    assert_eq!(next.map(local).as_deref(), Some("2026-12-03T09:00:00+11:00"));
    let next = next_calendar(rule("daily 18:00"), after, &Melbourne);
    assert_eq!(next.map(local).as_deref(), Some("2026-12-02T18:00:00+11:00"));
    // from Friday after its time: Monday
    let friday = at("2026-12-04T10:00:00+11:00");
    let next = next_calendar(rule("weekdays 09:00"), friday, &Melbourne);
    assert_eq!(next.map(local).as_deref(), Some("2026-12-07T09:00:00+11:00"));
    let next = next_calendar(rule("mon,thu 08:30"), after, &Melbourne);
    assert_eq!(next.map(local).as_deref(), Some("2026-12-03T08:30:00+11:00"));
    // exactly at its time is not after it
    let nine = at("2026-12-03T09:00:00+11:00");
    let next = next_calendar(rule("daily 09:00"), nine, &Melbourne);
    assert_eq!(next.map(local).as_deref(), Some("2026-12-04T09:00:00+11:00"));
}

#[test]
fn a_calendar_time_the_spring_change_skips_is_skipped_that_day() {
    // 02:30 doesn't happen on 4 October: the clocks go from 02:00 to 03:00
    let after = at("2026-10-03T03:00:00+10:00");
    let next = next_calendar(rule("daily 02:30"), after, &Melbourne);
    assert_eq!(next.map(local).as_deref(), Some("2026-10-05T02:30:00+11:00"));
    // the day's other times keep to the new offset
    let next = next_calendar(rule("daily 09:00"), after, &Melbourne);
    assert_eq!(next.map(local).as_deref(), Some("2026-10-03T09:00:00+10:00"));
    let next = next_calendar(rule("daily 09:00"), at("2026-10-03T10:00:00+10:00"), &Melbourne);
    assert_eq!(next.map(local).as_deref(), Some("2026-10-04T09:00:00+11:00"));
}

#[test]
fn a_calendar_time_the_autumn_change_repeats_runs_once_at_its_first() {
    // 02:30 happens twice on 5 April: at +11:00, then at +10:00
    let after = at("2026-04-04T03:00:00+11:00");
    let first = next_calendar(rule("daily 02:30"), after, &Melbourne).expect("a time");
    assert_eq!(first, at("2026-04-05T02:30:00+11:00"));
    // after that run, the repeat is not a second one
    let next = next_calendar(rule("daily 02:30"), first, &Melbourne);
    assert_eq!(next.map(local).as_deref(), Some("2026-04-06T02:30:00+10:00"));
}

#[test]
fn every_counts_from_when_it_was_made_in_absolute_time() {
    let created = at("2026-12-02T09:17:00+11:00");
    let two_hours = every("2h");
    assert_eq!(first_due(&two_hours, created, &Melbourne), Some(created + 7200));
    let next = next_after(&two_hours, created, created + 5 * 3600, &Melbourne);
    assert_eq!(next, Some(created + 6 * 3600));
    // exactly on a step: the next step
    let next = next_after(&two_hours, created, created + 4 * 3600, &Melbourne);
    assert_eq!(next, Some(created + 6 * 3600));
    // across a change of offset, still every 2 hours of real time
    let created = at("2026-04-05T01:00:00+11:00");
    let next = next_after(&two_hours, created, created + 3 * 3600, &Melbourne);
    assert_eq!(next.map(local).as_deref(), Some("2026-04-05T04:00:00+10:00"));
}

#[test]
fn a_one_off_is_due_at_its_time_and_then_never_again() {
    let once = Schedule { at: Some("2026-12-02T18:00:00+11:00".into()), ..Schedule::default() };
    let created = at("2026-12-02T09:00:00+11:00");
    let due = first_due(&once, created, &Melbourne).expect("a time");
    assert_eq!(due, at("2026-12-02T18:00:00+11:00"));
    assert_eq!(next_after(&once, created, due, &Melbourne), None);
    assert_eq!(decide(&once, created, due, due - 1, &Melbourne), Due::NotYet);
    let ran = Due::Run { skipped: 0, next: None };
    assert_eq!(decide(&once, created, due, due, &Melbourne), ran);
    // within the default grace of an hour, and beyond it
    assert_eq!(decide(&once, created, due, due + 3600, &Melbourne), ran);
    assert_eq!(decide(&once, created, due, due + 3601, &Melbourne), Due::Skip { skipped: 1, next: None });
}

#[test]
fn of_several_missed_runs_only_the_latest_may_run() {
    let created = at("2026-12-02T09:00:00+11:00");
    let hourly = every("1h");
    let due = created + 3600;
    // asleep for four and a half hours: five runs missed, the latest 30 minutes ago, within the grace
    let now = due + 4 * 3600 + 1800;
    assert_eq!(decide(&hourly, created, due, now, &Melbourne), Due::Run { skipped: 4, next: Some(due + 5 * 3600) });
    // with a grace of 15 minutes, all five are skipped
    let short = Schedule { grace: Some("15m".into()), ..hourly };
    assert_eq!(decide(&short, created, due, now, &Melbourne), Due::Skip { skipped: 5, next: Some(due + 5 * 3600) });
}

#[test]
fn missed_calendar_runs_are_counted_day_by_day() {
    let daily = calendar("daily 09:00");
    let created = at("2026-11-30T08:00:00+11:00");
    let due = first_due(&daily, created, &Melbourne).expect("a time");
    assert_eq!(local(due), "2026-11-30T09:00:00+11:00");
    // the Mac asleep until 09:20 on 2 December: three missed, the last within the grace
    let now = at("2026-12-02T09:20:00+11:00");
    assert_eq!(
        decide(&daily, created, due, now, &Melbourne),
        Due::Run { skipped: 2, next: Some(at("2026-12-03T09:00:00+11:00")) }
    );
    let now = at("2026-12-02T11:00:00+11:00");
    assert_eq!(
        decide(&daily, created, due, now, &Melbourne),
        Due::Skip { skipped: 3, next: Some(at("2026-12-03T09:00:00+11:00")) }
    );
}
