//! Schedule cadences, in Laravel's own words: `daily at 02:00`,
//! `weekly on monday at 9:00`, `every 5 minutes`. Each becomes a cron expression.

const WEEKDAYS: [&str; 7] =
    ["sunday", "monday", "tuesday", "wednesday", "thursday", "friday", "saturday"];

pub const HELP: &str = "cadences: hourly, daily at HH:MM, weekly on monday at HH:MM, monthly, \
     every minute, every N minutes, every N hours, every monday at HH:MM, cron * * * * *";

/// Translate a cadence into a five-field cron expression.
pub fn cron(text: &str) -> Result<String, String> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let Some((first, rest)) = words.split_first() else {
        return Err("the cadence is empty".into());
    };
    let (cron, left) = match *first {
        "hourly" => ("0 * * * *".to_string(), rest),
        "daily" => {
            let ((h, m), left) = at_time(rest)?;
            (format!("{m} {h} * * *"), left)
        }
        "weekly" => {
            let (day, rest) = match rest {
                ["on", name, tail @ ..] => (weekday(name)?, tail),
                _ => (0, rest),
            };
            let ((h, m), left) = at_time(rest)?;
            (format!("{m} {h} * * {day}"), left)
        }
        "monthly" => {
            let ((h, m), left) = at_time(rest)?;
            (format!("{m} {h} 1 * *"), left)
        }
        "cron" => {
            let fields: Vec<&str> = rest.iter().map(|f| f.trim_matches('"')).filter(|f| !f.is_empty()).collect();
            if fields.len() != 5 {
                return Err("a cron expression has five fields: minute hour day-of-month month day-of-week".into());
            }
            (fields.join(" "), &rest[rest.len()..])
        }
        "every" => match rest {
            [n, unit, tail @ ..] if n.parse::<u32>().is_ok() => {
                let n: u32 = n.parse().unwrap_or(0);
                let cron = match *unit {
                    "minute" | "minutes" if (1..=59).contains(&n) => format!("*/{n} * * * *"),
                    "hour" | "hours" if (1..=23).contains(&n) => format!("0 */{n} * * *"),
                    "minute" | "minutes" | "hour" | "hours" => {
                        return Err("this interval is out of range: minutes go from 1 to 59 and hours from 1 to 23".into())
                    }
                    _ => return Err(format!("expected `minutes` or `hours` after `every {n}`")),
                };
                (cron, tail)
            }
            ["minute", tail @ ..] => ("* * * * *".to_string(), tail),
            ["hour", tail @ ..] => ("0 * * * *".to_string(), tail),
            ["day", tail @ ..] => {
                let ((h, m), left) = at_time(tail)?;
                (format!("{m} {h} * * *"), left)
            }
            [day, tail @ ..] if WEEKDAYS.contains(day) => {
                let ((h, m), left) = at_time(tail)?;
                (format!("{m} {h} * * {}", weekday(day)?), left)
            }
            [unit, ..] => return Err(format!("unknown cadence `every {unit}`")),
            [] => return Err("`every` needs a unit, such as `every 5 minutes`".into()),
        },
        other => return Err(format!("unknown cadence `{other}`")),
    };
    match left.first() {
        Some(extra) => Err(format!("unexpected `{extra}` at the end of the cadence")),
        None => Ok(cron),
    }
}

fn weekday(name: &str) -> Result<usize, String> {
    WEEKDAYS.iter().position(|d| *d == name).ok_or_else(|| format!("`{name}` is not a weekday"))
}

/// Optional `at HH:MM`; midnight when absent.
fn at_time<'a, 'b>(words: &'a [&'b str]) -> Result<((u32, u32), &'a [&'b str]), String> {
    let ["at", time, rest @ ..] = words else {
        return Ok(((0, 0), words));
    };
    let parsed = time.split_once(':').and_then(|(h, m)| Some((h.parse::<u32>().ok()?, m.parse::<u32>().ok()?)));
    match parsed {
        Some((h, _)) if h > 23 => Err("hours go from 00 to 23".into()),
        Some((_, m)) if m > 59 => Err("minutes go from 00 to 59".into()),
        Some(time) => Ok((time, rest)),
        None => Err(format!("`{time}` is not a time such as `02:00`")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cadences() {
        for (text, expected) in [
            ("every day at 02:00", "0 2 * * *"),
            ("every monday at 09:30", "30 9 * * 1"),
            ("every 15 minutes", "*/15 * * * *"),
            ("cron 0 */6 * * *", "0 */6 * * *"),
            ("cron \"0 */6 * * *\"", "0 */6 * * *"),
            ("every hour", "0 * * * *"),
            ("daily at 13:05", "5 13 * * *"),
            ("weekly on friday at 17:00", "0 17 * * 5"),
            ("hourly", "0 * * * *"),
            ("monthly", "0 0 1 * *"),
            ("every minute", "* * * * *"),
        ] {
            assert_eq!(cron(text).as_deref(), Ok(expected), "{text}");
        }
        for bad in ["", "sometimes", "daily at 25:00", "every 90 minutes", "weekly on someday", "daily at noon", "hourly please", "cron * *"] {
            assert!(cron(bad).is_err(), "{bad}");
        }
    }
}
