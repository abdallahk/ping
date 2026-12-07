//! The app's schedule, as Laravel's scheduler reads it: which of its tasks
//! are due at a minute, each read on the clock of its own time zone, as
//! `->timezone()` reads it, so that a task moves when the clocks change.
//! The zones' rules are the tz database's, as POSIX writes them.

use super::values::{civil, days_from_civil};
pub use super::values::{date_text, parse_date};
use crate::app::{AppManifest, ScheduleInfo};

/// Each time zone's rule, as the tz database ends each zone's file with it.
const ZONES: &str = include_str!("zones.txt");

/// The tasks due at a minute, in the order the app keeps them, each by the
/// name every language gives it (`highlevel:PruneDrafts:1`). A task that is
/// paused, or whose job is given values a schedule does not give, is not on
/// the schedule.
pub fn due(app: &AppManifest, at: i64) -> Vec<(String, &ScheduleInfo)> {
    let minute = at - at.rem_euclid(60);
    tasks(app).filter(|(_, s)| due_at(s, minute)).collect()
}

/// The tasks on the schedule, each by its name.
fn tasks(app: &AppManifest) -> impl Iterator<Item = (String, &ScheduleInfo)> {
    app.schedules
        .iter()
        .enumerate()
        .filter(|(_, s)| !s.paused && app.job(&s.job).is_some_and(|job| job.params.is_empty()))
        .map(|(i, s)| (format!("highlevel:{}:{}", s.job, i + 1), s))
}

/// The sample records as they are at a moment: made in the days before it.
pub fn sample_at(app: &AppManifest, at: i64) -> serde_json::Value {
    super::world::sample(app, at).to_json()
}

/// Whether a task is due in the minute that starts at `minute`, read on its zone's clock.
fn due_at(task: &ScheduleInfo, minute: i64) -> bool {
    let (Some(cron), Some(zone)) = (Cron::parse(&task.cron), Zone::named(&task.timezone)) else { return false };
    cron.names(minute + zone.offset(minute))
}

/// How far ahead the moments are looked for: a little over a year.
const AHEAD: i64 = 400 * 86_400;

/// The clock changes whose minutes are played: those in a year from the start.
const YEAR: i64 = 365 * 86_400;

/// The minutes that show when each task is due: the first minute it is due
/// after `from`; where its zone changes its clocks, for each change in the
/// year after `from` (the clocks put forward and put back), the last minute
/// it is due before the change and the first after it; and beside each of
/// them, the hour before, the hour after and the same minute the next day.
/// In order, each once.
pub fn moments(app: &AppManifest, from: i64) -> Vec<i64> {
    let from = from - from.rem_euclid(60);
    let mut out = Vec::new();
    for (_, task) in tasks(app) {
        let (Some(cron), Some(zone)) = (Cron::parse(&task.cron), Zone::named(&task.timezone)) else { continue };
        let is_due = |minute: i64| cron.names(minute + zone.offset(minute));
        let mut found = Vec::new();
        found.extend(first(from + 60, 60, &is_due));
        let changes = std::iter::successors(zone.change_after(from), |change| zone.change_after(change + 3600));
        for change in changes.take_while(|change| *change <= from + YEAR) {
            found.extend(first(change - 60, -60, &is_due).filter(|at| *at > from));
            found.extend(first(change, 60, &is_due));
        }
        for at in found {
            out.extend([at, at - 3600, at + 3600, at + 86_400]);
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// The first minute from `start`, stepping by `step` seconds, that is due.
fn first(start: i64, step: i64, is_due: &impl Fn(i64) -> bool) -> Option<i64> {
    let start = start - start.rem_euclid(60);
    (0..AHEAD / 60).map(|n| start + n * step).find(|minute| is_due(*minute))
}

// ------------------------------------------------------------ time zones

/// A time zone's rule: its offset from UTC, and when it keeps another one.
#[derive(Debug, Clone, PartialEq)]
pub struct Zone {
    /// Seconds east of UTC, in standard time.
    standard: i64,
    /// Seconds east of UTC in summer time, and when it starts and ends.
    summer: Option<(i64, Change, Change)>,
}

/// When the clocks change: a day of the year and a time of it, on the clock
/// as it reads before the change.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Change {
    day: Day,
    time: i64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Day {
    /// `Jn`: the nth day of the year, 1 to 365, never the 29th of February.
    Julian(i64),
    /// `n`: the nth day of the year, from 0, counting the 29th of February.
    Count(i64),
    /// `Mm.w.d`: in month m, the wth (5 is the last) weekday d (0 is Sunday).
    Month(i64, i64, i64),
}

impl Zone {
    /// The zone of that name, as the tz database has it.
    pub fn named(name: &str) -> Option<Zone> {
        let rule = ZONES.lines().filter(|line| !line.starts_with('#')).find_map(|line| line.split_once(' ').filter(|(zone, _)| *zone == name).map(|(_, rule)| rule))?;
        Zone::parse(rule)
    }

    /// A rule as POSIX writes it: `GMT0BST,M3.5.0/1,M10.5.0`.
    fn parse(text: &str) -> Option<Zone> {
        let mut rest = text;
        abbreviation(&mut rest)?;
        let standard = -clock(&mut rest)?;
        if rest.is_empty() {
            return Some(Zone { standard, summer: None });
        }
        abbreviation(&mut rest)?;
        let summer = if rest.is_empty() || rest.starts_with(',') { standard + 3600 } else { -clock(&mut rest)? };
        let (start, end) = if rest.is_empty() {
            // The rule POSIX takes when none is given: the United States'.
            (Change { day: Day::Month(3, 2, 0), time: 7200 }, Change { day: Day::Month(11, 1, 0), time: 7200 })
        } else {
            rest = rest.strip_prefix(',')?;
            let start = change(&mut rest)?;
            rest = rest.strip_prefix(',')?;
            let end = change(&mut rest)?;
            (start, end)
        };
        rest.is_empty().then_some(Zone { standard, summer: Some((summer, start, end)) })
    }

    /// The offset from UTC, in seconds east of it, that the zone keeps at a moment.
    pub fn offset(&self, at: i64) -> i64 {
        let Some((summer, start, end)) = self.summer else { return self.standard };
        let (year, _, _) = civil((at + self.standard).div_euclid(86_400));
        let starts = start.on(year) - self.standard;
        let ends = end.on(year) - summer;
        let within = if starts < ends { starts <= at && at < ends } else { !(ends <= at && at < starts) };
        if within {
            summer
        } else {
            self.standard
        }
    }

    /// The first moment after `from` at which the zone changes its offset.
    pub fn change_after(&self, from: i64) -> Option<i64> {
        self.summer?;
        let mut at = from - from.rem_euclid(3600);
        let mut before = self.offset(at);
        for _ in 0..AHEAD / 3600 {
            at += 3600;
            let now = self.offset(at);
            if now != before {
                // To the minute, within the hour.
                return (at - 3600..=at).step_by(60).find(|minute| self.offset(*minute) == now);
            }
            before = now;
        }
        None
    }
}

impl Change {
    /// The moment it happens in a year, as seconds since 1970 on the zone's clock.
    fn on(&self, year: i64) -> i64 {
        let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
        let first = days_from_civil(year, 1, 1);
        let day = match self.day {
            Day::Julian(n) => first + n - 1 + i64::from(leap && n >= 60),
            Day::Count(n) => first + n,
            Day::Month(month, week, weekday) => {
                let start = days_from_civil(year, month, 1);
                // The first of the month's weekday: 1970-01-01 was a Thursday.
                let mut day = start + (weekday - (start + 4).rem_euclid(7)).rem_euclid(7) + (week - 1) * 7;
                let next = if month == 12 { days_from_civil(year + 1, 1, 1) } else { days_from_civil(year, month + 1, 1) };
                while day >= next {
                    day -= 7;
                }
                day
            }
        };
        day * 86_400 + self.time
    }
}

/// A zone's abbreviation, `GMT` or `<+03>`, taken off the front.
fn abbreviation(rest: &mut &str) -> Option<()> {
    let length = if let Some(quoted) = rest.strip_prefix('<') {
        quoted.find('>')? + 2
    } else {
        rest.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(rest.len())
    };
    (length >= 3).then(|| *rest = &rest[length..])
}

/// `[+-]hh[:mm[:ss]]`, in seconds, taken off the front.
fn clock(rest: &mut &str) -> Option<i64> {
    let sign = match rest.as_bytes().first() {
        Some(b'-') => -1,
        _ => 1,
    };
    let text = rest.trim_start_matches(['+', '-']);
    let length = text.find(|c: char| !(c.is_ascii_digit() || c == ':')).unwrap_or(text.len());
    let mut seconds = 0;
    for (part, unit) in text[..length].split(':').zip([3600, 60, 1]) {
        seconds += part.parse::<i64>().ok()? * unit;
    }
    *rest = &text[length..];
    Some(sign * seconds)
}

/// A change of the clocks, `M3.5.0/1`, taken off the front.
fn change(rest: &mut &str) -> Option<Change> {
    let length = rest.find([',', '/']).unwrap_or(rest.len());
    let (day, after) = rest.split_at(length);
    let day = if let Some(n) = day.strip_prefix('J') {
        Day::Julian(n.parse().ok()?)
    } else if let Some(m) = day.strip_prefix('M') {
        let parts: Vec<i64> = m.split('.').map(str::parse).collect::<Result<_, _>>().ok()?;
        let [month, week, weekday] = parts[..] else { return None };
        Day::Month(month, week, weekday)
    } else {
        Day::Count(day.parse().ok()?)
    };
    *rest = after;
    let time = match rest.strip_prefix('/') {
        Some(time) => {
            *rest = time;
            clock(rest)?
        }
        None => 7200,
    };
    Some(Change { day, time })
}

// ---------------------------------------------------------------- cron

/// A cron expression of five fields, as Laravel reads one: months and days
/// of the week may be named (`JAN`, `MON`), Sunday is 0 or 7, `L` is the
/// last day of the month, and a day is named by its day of the month or its
/// day of the week, whichever matches, when both are given.
#[derive(Debug, Clone, PartialEq)]
pub struct Cron {
    /// The values each field names, one bit each.
    fields: [u64; 5],
    /// The last day of the month is named.
    last: bool,
    /// Both the day of the month and the day of the week are given.
    either: bool,
}

const MONTHS: [&str; 12] = ["JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC"];
const WEEKDAYS: [&str; 7] = ["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"];

impl Cron {
    pub fn parse(expression: &str) -> Option<Cron> {
        let fields: Vec<&str> = expression.split_whitespace().collect();
        let [minute, hour, day, month, weekday] = fields[..] else { return None };
        let any = |field: &str| field == "*" || field == "?";
        let last = day.split(',').any(|part| part.eq_ignore_ascii_case("L"));
        let days: Vec<&str> = day.split(',').filter(|part| !part.eq_ignore_ascii_case("L")).collect();
        let mut weekdays = bits(weekday, 0, 7, &WEEKDAYS)?;
        // Sunday is 0 or 7.
        if weekdays & (1 << 7) != 0 {
            weekdays |= 1;
        }
        Some(Cron {
            fields: [
                bits(minute, 0, 59, &[])?,
                bits(hour, 0, 23, &[])?,
                if days.is_empty() { 0 } else { bits(&days.join(","), 1, 31, &[])? },
                bits(month, 1, 12, &MONTHS)?,
                weekdays,
            ],
            last,
            either: !any(day) && !any(weekday),
        })
    }

    /// Whether it names the minute that starts at `local`, seconds since 1970 on a clock.
    pub fn names(&self, local: i64) -> bool {
        let days = local.div_euclid(86_400);
        let seconds = local.rem_euclid(86_400);
        let (_, month, day) = civil(days);
        let weekday = (days + 4).rem_euclid(7);
        let has = |field: usize, value: i64| self.fields[field] & (1 << value) != 0;
        if !(has(0, seconds / 60 % 60) && has(1, seconds / 3600) && has(3, month)) {
            return false;
        }
        let last = self.last && civil(days + 1).1 != month;
        let by_date = has(2, day) || last;
        let by_weekday = has(4, weekday);
        if self.either {
            by_date || by_weekday
        } else {
            by_date && by_weekday
        }
    }
}

/// The values a field names, one bit each: `*`, `5`, `1-5`, `*/15`,
/// `0-30/10`, `MON-FRI`, or a list of them.
fn bits(field: &str, low: i64, high: i64, names: &[&str]) -> Option<u64> {
    let value = |text: &str| -> Option<i64> {
        let n = names.iter().position(|name| name.eq_ignore_ascii_case(text)).map(|i| i as i64 + low).or_else(|| text.parse().ok())?;
        (low..=high).contains(&n).then_some(n)
    };
    let mut out = 0u64;
    for part in field.split(',') {
        let (range, step) = match part.split_once('/') {
            Some((range, step)) => (range, step.parse::<i64>().ok().filter(|step| *step >= 1)?),
            None => (part, 1),
        };
        let (from, to) = if range == "*" || range == "?" {
            (low, high)
        } else if let Some((a, b)) = range.split_once('-') {
            (value(a)?, value(b)?)
        } else {
            let a = value(range)?;
            (a, if step > 1 { high } else { a })
        };
        let mut n = from;
        while n <= to {
            out |= 1 << n;
            n += step;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dry::values::parse_date;

    fn at(text: &str) -> i64 {
        parse_date(text).unwrap()
    }

    #[test]
    fn a_zone_keeps_summer_time_as_the_tz_database_says() {
        let london = Zone::named("Europe/London").unwrap();
        assert_eq!(london.offset(at("2026-01-19 09:00:00")), 0);
        assert_eq!(london.offset(at("2026-03-29 00:59:00")), 0);
        assert_eq!(london.offset(at("2026-03-29 01:00:00")), 3600);
        assert_eq!(london.offset(at("2026-10-25 00:59:00")), 3600);
        assert_eq!(london.offset(at("2026-10-25 01:00:00")), 0);
        assert_eq!(london.change_after(at("2026-01-15 09:00:00")), Some(at("2026-03-29 01:00:00")));
        let new_york = Zone::named("America/New_York").unwrap();
        assert_eq!(new_york.offset(at("2026-03-08 06:59:00")), -5 * 3600);
        assert_eq!(new_york.offset(at("2026-03-08 07:00:00")), -4 * 3600);
        assert_eq!(new_york.offset(at("2026-11-01 06:00:00")), -5 * 3600);
        // The south keeps summer over the new year.
        let sydney = Zone::named("Australia/Sydney").unwrap();
        assert_eq!(sydney.offset(at("2026-01-15 00:00:00")), 11 * 3600);
        assert_eq!(sydney.offset(at("2026-07-15 00:00:00")), 10 * 3600);
        assert_eq!(Zone::named("Asia/Kolkata").unwrap().offset(at("2026-07-15 00:00:00")), 5 * 3600 + 1800);
        assert_eq!(Zone::named("UTC").unwrap().offset(at("2026-07-15 00:00:00")), 0);
        assert_eq!(Zone::named("Mars/Olympus"), None);
        // Every zone of the table reads.
        for line in ZONES.lines().filter(|line| !line.starts_with('#')) {
            let (name, rule) = line.split_once(' ').unwrap();
            assert!(Zone::parse(rule).is_some(), "{name}: {rule}");
        }
    }

    #[test]
    fn a_cron_expression_names_minutes_as_laravel_reads_it() {
        let names = |cron: &str, when: &str| Cron::parse(cron).unwrap().names(at(when));
        assert!(names("0 9 * * 1", "2026-01-19 09:00:00"));
        assert!(!names("0 9 * * 1", "2026-01-20 09:00:00"));
        assert!(names("0 9 * * MON", "2026-01-19 09:00:00"));
        assert!(names("*/15 * * * *", "2026-01-19 09:45:00"));
        assert!(!names("*/15 * * * *", "2026-01-19 09:46:00"));
        assert!(names("0 0 * * 7", "2026-01-18 00:00:00"));
        assert!(names("0 0 L * *", "2026-02-28 00:00:00"));
        assert!(!names("0 0 L * *", "2026-02-27 00:00:00"));
        // A day of the month or of the week, when both are given.
        assert!(names("0 0 1 * 1", "2026-01-19 00:00:00"));
        assert!(names("0 0 1 * 1", "2026-02-01 00:00:00"));
        assert!(!names("0 0 1 * 1", "2026-02-03 00:00:00"));
        assert!(names("0 9-17/4 * JAN-MAR 1-5", "2026-03-02 13:00:00"));
        assert_eq!(Cron::parse("0 9 * *"), None);
        assert_eq!(Cron::parse("0 25 * * *"), None);
    }

    #[test]
    fn a_task_in_a_time_zone_moves_when_its_clocks_change() {
        let project = crate::project::Project::locate(Some(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/shop")))).unwrap();
        let (source, _) = crate::source::load(&project.sources().unwrap());
        let app = crate::app::from_source(&source).unwrap();
        let due = |when: &str| due(&app, at(when)).into_iter().map(|(name, _)| name).collect::<Vec<_>>();
        assert_eq!(due("2026-01-16 02:00:00"), ["highlevel:PruneDrafts:1"]);
        assert_eq!(due("2026-01-16 02:00:59"), ["highlevel:PruneDrafts:1"]);
        assert!(due("2026-01-16 02:01:00").is_empty());
        // Monday at 09:00 in London: 09:00 UTC in the winter, 08:00 in the summer.
        assert_eq!(due("2026-03-23 09:00:00"), ["highlevel:PruneDrafts:2"]);
        assert!(due("2026-03-23 08:00:00").is_empty());
        assert_eq!(due("2026-03-30 08:00:00"), ["highlevel:PruneDrafts:2"]);
        assert!(due("2026-03-30 09:00:00").is_empty());
        assert!(due("2026-03-31 08:00:00").is_empty());
        // And back to 09:00 UTC once the clocks are put back, on 25 October 2026.
        assert_eq!(due("2026-10-19 08:00:00"), ["highlevel:PruneDrafts:2"]);
        assert!(due("2026-10-19 09:00:00").is_empty());
        assert_eq!(due("2026-10-26 09:00:00"), ["highlevel:PruneDrafts:2"]);
        assert!(due("2026-10-26 08:00:00").is_empty());
        let moments: Vec<String> = moments(&app, at("2026-01-15 09:00:00")).into_iter().map(crate::dry::values::date_text).collect();
        let weekly = [
            // The first Monday after the test moment, and the hours beside it.
            "2026-01-19 08:00:00", "2026-01-19 09:00:00", "2026-01-19 10:00:00", "2026-01-20 09:00:00",
            // The last Monday before the clocks are put forward, and the first after.
            "2026-03-23 08:00:00", "2026-03-23 09:00:00", "2026-03-23 10:00:00", "2026-03-24 09:00:00",
            "2026-03-30 07:00:00", "2026-03-30 08:00:00", "2026-03-30 09:00:00", "2026-03-31 08:00:00",
            // The last Monday before they are put back, and the first after.
            "2026-10-19 07:00:00", "2026-10-19 08:00:00", "2026-10-19 09:00:00", "2026-10-20 08:00:00",
            "2026-10-26 08:00:00", "2026-10-26 09:00:00", "2026-10-26 10:00:00", "2026-10-27 09:00:00",
        ];
        let daily = ["2026-01-16 01:00:00", "2026-01-16 02:00:00", "2026-01-16 03:00:00", "2026-01-17 02:00:00"];
        let mut want: Vec<&str> = weekly.iter().chain(&daily).copied().collect();
        want.sort_unstable();
        assert_eq!(moments, want);
    }
}
