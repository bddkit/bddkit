//! The date functions: `<<now()>>`, `<<today()>>` and their `live_` and
//! `run_` forms. UTC and fixed offsets only, on the standard library.
//! `parse` is shared by the run and by the check before it.

use std::time::{SystemTime, UNIX_EPOCH};

const MINUTE_MS: i64 = 60_000;
const DAY_MS: i64 = 86_400_000;

/// How long one reading of the clock is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Scenario,
    Live,
    Run,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Rfc3339,
    Rfc3339Ms,
    Date,
    Unix,
    UnixMs,
    Http,
    Time,
}

/// One date slot, its arguments read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DateCall {
    pub scope: Scope,
    shift_ms: i64,
    format: Format,
    /// Minutes east of UTC; `None` is UTC, written `Z`.
    offset: Option<i64>,
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// The value of one date slot, `None` when `name` is not a date function.
/// `reading` gives the clock of the slot's scope. Every error names the call.
pub fn evaluate(
    name: &str,
    args: &str,
    reading: impl FnOnce(Scope) -> i64,
) -> Option<Result<String, String>> {
    Some(parse(name, args)?.and_then(|call| {
        call.render(reading(call.scope))
            .map_err(|e| format!("{name}({args}): {e}"))
    }))
}

/// `None` when `name` is not a date function. The arguments come in any order
/// and are told apart by their form: `+03:00` is an offset, `+14d` a shift, a
/// word a format.
pub fn parse(name: &str, args: &str) -> Option<Result<DateCall, String>> {
    let (scope, today) = match name {
        "now" => (Scope::Scenario, false),
        "today" => (Scope::Scenario, true),
        "live_now" => (Scope::Live, false),
        "live_today" => (Scope::Live, true),
        "run_now" => (Scope::Run, false),
        "run_today" => (Scope::Run, true),
        _ => return None,
    };
    Some(arguments(scope, today, args).map_err(|e| format!("{name}({args}): {e}")))
}

fn arguments(scope: Scope, today: bool, args: &str) -> Result<DateCall, String> {
    let (mut shift, mut format, mut offset) = (None, None, None);
    let listed = (!args.trim().is_empty()).then(|| args.split(','));
    for arg in listed.into_iter().flatten().map(str::trim) {
        let repeated = if !arg.starts_with(['+', '-']) {
            format.replace(parse_format(arg)?).is_some()
        } else if arg.contains(':') {
            offset.replace(parse_offset(arg)?).is_some()
        } else {
            shift.replace(parse_shift(arg, today)?).is_some()
        };
        if repeated {
            return Err(format!("{arg:?}: a second argument of the same kind"));
        }
    }
    let default = if today { Format::Date } else { Format::Rfc3339 };
    Ok(DateCall {
        scope,
        shift_ms: shift.unwrap_or(0),
        format: format.unwrap_or(default),
        offset,
    })
}

fn parse_format(arg: &str) -> Result<Format, String> {
    Ok(match arg {
        "rfc3339" => Format::Rfc3339,
        "rfc3339_ms" => Format::Rfc3339Ms,
        "date" => Format::Date,
        "unix" => Format::Unix,
        "unix_ms" => Format::UnixMs,
        "http" => Format::Http,
        "time" => Format::Time,
        _ => {
            return Err(format!(
                "unknown argument {arg:?}; a format is rfc3339, rfc3339_ms, date, unix, unix_ms, http or time, a shift is like +14d, an offset like +03:00"
            ));
        }
    })
}

/// `+HH:MM` or `-HH:MM`, in minutes.
fn parse_offset(arg: &str) -> Result<i64, String> {
    let bad = || format!("{arg:?} is not an offset; write it as +03:00");
    let sign = if arg.starts_with('-') { -1 } else { 1 };
    let (hours, minutes) = arg[1..].split_once(':').ok_or_else(bad)?;
    let two = |part: &str, max: i64| {
        (part.len() == 2 && part.bytes().all(|b| b.is_ascii_digit()))
            .then(|| part.parse::<i64>().ok())
            .flatten()
            .filter(|n| *n <= max)
            .ok_or_else(bad)
    };
    Ok(sign * (two(hours, 23)? * 60 + two(minutes, 59)?))
}

fn parse_shift(arg: &str, today: bool) -> Result<i64, String> {
    let units = if today { "d" } else { "d, h or m" };
    let bad = || format!("{arg:?} is not a shift; the unit is {units}, as in +14d");
    let unit = match arg.chars().next_back() {
        Some('d') => DAY_MS,
        Some('h') if !today => 60 * MINUTE_MS,
        Some('m') if !today => MINUTE_MS,
        _ => return Err(bad()),
    };
    let count = &arg[..arg.len() - 1];
    if count.len() < 2 || !count[1..].bytes().all(|b| b.is_ascii_digit()) {
        return Err(bad());
    }
    count
        .parse::<i64>()
        .ok()
        .and_then(|n| n.checked_mul(unit))
        .ok_or_else(|| format!("{arg:?} is too large"))
}

impl DateCall {
    /// The value for the clock reading `instant`, in Unix milliseconds.
    pub fn render(&self, instant: i64) -> Result<String, String> {
        let out_of_range = || "the date is outside the years 0000 to 9999".to_string();
        let utc = instant
            .checked_add(self.shift_ms)
            .ok_or_else(out_of_range)?;
        // `unix`, `unix_ms` and `http` name the instant, not a wall clock.
        let east = match self.format {
            Format::Unix | Format::UnixMs | Format::Http => 0,
            _ => self.offset.unwrap_or(0),
        };
        let local = utc.checked_add(east * MINUTE_MS).ok_or_else(out_of_range)?;
        let days = local.div_euclid(DAY_MS);
        let (year, month, day) = civil(days);
        if !(0..=9999).contains(&year) {
            return Err(out_of_range());
        }
        let rest = local.rem_euclid(DAY_MS);
        let date = format!("{year:04}-{month:02}-{day:02}");
        let time = format!(
            "{:02}:{:02}:{:02}",
            rest / 3_600_000,
            rest / MINUTE_MS % 60,
            rest / 1_000 % 60
        );
        let zone = self.offset.map_or_else(
            || "Z".to_string(),
            |minutes| {
                let sign = if minutes < 0 { '-' } else { '+' };
                let minutes = minutes.abs();
                format!("{sign}{:02}:{:02}", minutes / 60, minutes % 60)
            },
        );
        Ok(match self.format {
            Format::Rfc3339 => format!("{date}T{time}{zone}"),
            Format::Rfc3339Ms => format!("{date}T{time}.{:03}{zone}", rest % 1_000),
            Format::Date => date,
            Format::Unix => utc.div_euclid(1_000).to_string(),
            Format::UnixMs => utc.to_string(),
            Format::Time => time,
            Format::Http => {
                // 1970-01-01 was a Thursday.
                let weekday = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
                let months = [
                    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov",
                    "Dec",
                ];
                format!(
                    "{}, {day:02} {} {year:04} {time} GMT",
                    weekday[index((days + 4).rem_euclid(7))],
                    months[index(month - 1)]
                )
            }
        })
    }
}

fn index(n: i64) -> usize {
    usize::try_from(n).unwrap_or(0)
}

/// Year, month and day of a day number counted from 1970-01-01 (H. Hinnant).
fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(month <= 2), month, day)
}

/// RFC 3339 in UTC with milliseconds, as the Markdown report writes times.
pub fn rfc3339_ms(instant: i64) -> String {
    let call = DateCall {
        scope: Scope::Live,
        shift_ms: 0,
        format: Format::Rfc3339Ms,
        offset: None,
    };
    call.render(instant).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2024-02-28T23:30:15.042Z, a Wednesday before a leap day.
    const AT: i64 = 1_709_163_015_042;

    fn at(name: &str, args: &str) -> Result<String, String> {
        parse(name, args).expect("a date function")?.render(AT)
    }

    #[test]
    fn every_format_renders_the_same_instant() {
        for (args, want) in [
            ("", "2024-02-28T23:30:15Z"),
            ("rfc3339", "2024-02-28T23:30:15Z"),
            ("rfc3339_ms", "2024-02-28T23:30:15.042Z"),
            ("date", "2024-02-28"),
            ("unix", "1709163015"),
            ("unix_ms", "1709163015042"),
            ("http", "Wed, 28 Feb 2024 23:30:15 GMT"),
            ("time", "23:30:15"),
        ] {
            assert_eq!(at("now", args).unwrap(), want, "{args}");
        }
        assert_eq!(at("today", "").unwrap(), "2024-02-28");
        assert_eq!(at("today", "unix").unwrap(), "1709163015");
    }

    #[test]
    fn shifts_cross_a_leap_day_a_month_and_the_epoch() {
        assert_eq!(at("today", "+1d").unwrap(), "2024-02-29");
        assert_eq!(at("today", "+2d").unwrap(), "2024-03-01");
        assert_eq!(at("now", "+30m").unwrap(), "2024-02-29T00:00:15Z");
        assert_eq!(at("now", "-24h").unwrap(), "2024-02-27T23:30:15Z");
        assert_eq!(at("today", "-19782d").unwrap(), "1969-12-31");
    }

    #[test]
    fn an_offset_changes_the_wall_clock_and_the_date_but_not_the_instant() {
        assert_eq!(at("now", "+03:00").unwrap(), "2024-02-29T02:30:15+03:00");
        assert_eq!(at("today", "+03:00").unwrap(), "2024-02-29");
        assert_eq!(at("now", "-05:30, time").unwrap(), "18:00:15");
        assert_eq!(at("now", "unix, +03:00").unwrap(), "1709163015");
        assert_eq!(at("now", "unix_ms,+03:00").unwrap(), "1709163015042");
        assert_eq!(
            at("now", "http, +03:00").unwrap(),
            "Wed, 28 Feb 2024 23:30:15 GMT"
        );
        assert_eq!(
            at("now", "+2h, rfc3339, +03:00").unwrap(),
            "2024-02-29T04:30:15+03:00"
        );
    }

    #[test]
    fn a_wrong_argument_is_an_error_naming_the_call() {
        for (name, args) in [
            ("now", "banana"),
            ("now", "+1w"),
            ("now", "+d"),
            ("now", "+1.5d"),
            ("now", "+03"),
            ("now", "+3:00"),
            ("now", "+24:00"),
            ("now", "+03:60"),
            ("now", "+1d, +2h"),
            ("now", "date, unix"),
            ("now", "unix,"),
            ("today", "+2h"),
            ("live_today", "+2m"),
            ("run_now", "+99999999999999999d"),
        ] {
            let error = parse(name, args).expect("a date function").unwrap_err();
            assert!(error.starts_with(&format!("{name}({args})")), "{error}");
        }
        let error = evaluate("now", "+9000000d", |_| AT)
            .expect("a date function")
            .unwrap_err();
        assert!(error.starts_with("now(+9000000d): "), "{error}");
        assert!(parse("unique", "").is_none());
    }

    #[test]
    fn the_report_time_is_rfc_3339_utc() {
        assert_eq!(rfc3339_ms(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(rfc3339_ms(1_760_000_000_123), "2025-10-09T08:53:20.123Z");
        assert_eq!(rfc3339_ms(951_782_400_000), "2000-02-29T00:00:00.000Z");
    }
}
