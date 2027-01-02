//! Times at which a rule applies or a space turns on.

use crate::i18n::tr;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

const MINUTES_PER_HOUR: u16 = 60;
const MINUTES_PER_DAY: u16 = 24 * MINUTES_PER_HOUR;
const DAYS_PER_WEEK: i64 = 7;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Schedule {
    /// 1 is Monday, 7 is Sunday.
    pub days: Vec<u8>,
    /// `09:00`. Later than `to` means until the next day, the same all day.
    pub from: String,
    pub to: String,
    /// First and last day, such as `2026-12-30`. Empty means no limit.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub first_day: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub last_day: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// A local date and time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Moment {
    /// Days since 1970-01-01.
    pub date: i64,
    /// Since midnight.
    pub minute: u16,
}

impl Moment {
    /// Local minutes since 1970-01-01.
    pub fn total(self) -> i64 {
        self.date * i64::from(MINUTES_PER_DAY) + i64::from(self.minute)
    }

    fn from_total(total: i64) -> Self {
        let day = i64::from(MINUTES_PER_DAY);
        Self {
            date: total.div_euclid(day),
            minute: total.rem_euclid(day) as u16,
        }
    }
}

impl Schedule {
    pub fn covers(&self, now: Moment) -> bool {
        let (Some(from), Some(to)) = (minutes(&self.from), minutes(&self.to)) else {
            return false;
        };
        if from < to {
            return self.is_on(now.date) && (from..to).contains(&now.minute);
        }
        // Past midnight it still belongs to the day on which it began.
        self.is_on(now.date) && now.minute >= from || self.is_on(now.date - 1) && now.minute < to
    }

    fn is_on(&self, date: i64) -> bool {
        // An unreadable limit must not turn into none.
        let is_within = |limit: &str, holds: fn(i64, i64) -> bool| {
            limit.is_empty() || day_number(limit).is_some_and(|l| holds(date, l))
        };
        self.days.contains(&weekday(date))
            && is_within(&self.first_day, |date, first| date >= first)
            && is_within(&self.last_day, |date, last| date <= last)
    }

    /// Minutes from `now` until it may begin or end, whatever the day.
    pub(crate) fn minutes_to_change(&self, now: u16) -> Option<u16> {
        const DAY: u16 = MINUTES_PER_DAY;
        let until = |time: &str| Some((minutes(time)? + DAY - now - 1) % DAY + 1);
        [until(&self.from), until(&self.to)]
            .into_iter()
            .flatten()
            .min()
    }

    /// When it begins or ends next, both as in [`Moment::total`]. Where one day
    /// goes over into the next, nothing changes.
    pub(crate) fn next_change(&self, after: i64) -> Option<i64> {
        let (from, to) = (minutes(&self.from)?, minutes(&self.to)?);
        let lasts_until = if from < to { to } else { to + MINUTES_PER_DAY };
        // A night may have begun on the day before.
        let yesterday = Moment::from_total(after).date - 1;
        let first = day_number(&self.first_day).map_or(yesterday, |d| d.max(yesterday));
        let last = day_number(&self.last_day).unwrap_or(first);
        let week = first..=first + DAYS_PER_WEEK + 1;
        let last_week = (last - DAYS_PER_WEEK).max(first)..=last;
        week.chain(last_week)
            .filter(|&date| self.is_on(date))
            .flat_map(|date| [from, lasts_until].map(|minute| Moment { date, minute }.total()))
            .filter(|&at| {
                let is_on = |at| self.covers(Moment::from_total(at));
                at > after && is_on(at) != is_on(at - 1)
            })
            .min()
    }

    /// Why it can never be on, if so.
    pub fn problem(&self) -> Option<&'static str> {
        let is_date = |text: &String| text.is_empty() || day_number(text).is_some();
        if minutes(&self.from).is_none() || minutes(&self.to).is_none() {
            return Some(tr("Enter when it starts and ends"));
        }
        if !self.days.iter().any(|d| (1..=7).contains(d)) {
            return Some(tr("Choose at least one day"));
        }
        if !is_date(&self.first_day) || !is_date(&self.last_day) {
            return Some(tr("Enter a valid date"));
        }
        let limits = (day_number(&self.first_day), day_number(&self.last_day));
        matches!(limits, (Some(first), Some(last)) if first > last)
            .then_some(tr("The last day is before the first"))
    }
}

/// `09:30` as minutes since midnight.
fn minutes(text: &str) -> Option<u16> {
    let (hour, minute) = text.split_once(':')?;
    let (hour, minute): (u16, u16) = (hour.parse().ok()?, minute.parse().ok()?);
    (hour < 24 && minute < MINUTES_PER_HOUR).then_some(hour * MINUTES_PER_HOUR + minute)
}

/// 1 is Monday, 7 is Sunday.
fn weekday(date: i64) -> u8 {
    /// 1970 began on a Thursday.
    const OFFSET: i64 = 3;
    (date + OFFSET).rem_euclid(DAYS_PER_WEEK) as u8 + 1
}

fn days_in(year: i64, month: i64) -> i64 {
    let is_leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    match month {
        2 if is_leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// `2026-12-30` as days since 1970-01-01.
fn day_number(text: &str) -> Option<i64> {
    let mut parts = text.splitn(3, '-').map(|p| p.parse::<u16>().ok());
    let (year, month, day) = (parts.next()??, parts.next()??, parts.next()??);
    date_of(year, month, day)
}

/// Days since 1970-01-01, or `None` if there is no such day.
pub fn date_of(year: u16, month: u16, day: u16) -> Option<i64> {
    let (year, month, day) = (i64::from(year), i64::from(month), i64::from(day));
    if !(1970..=9999).contains(&year)
        || !(1..=12).contains(&month)
        || !(1..=days_in(year, month)).contains(&day)
    {
        return None;
    }
    let before = year - 1;
    let leap_days = |y: i64| y / 4 - y / 100 + y / 400;
    let years = (year - 1970) * 365 + leap_days(before) - leap_days(1969);
    let months: i64 = (1..month).map(|m| days_in(year, m)).sum();
    Some(years + months + day - 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A day of the week that begins on Monday, 2026-12-28.
    fn at(day: i64, time: &str) -> Moment {
        Moment {
            date: date_of(2026, 12, 27).unwrap() + day,
            minute: minutes(time).unwrap(),
        }
    }

    fn schedule(days: &[u8], from: &str, to: &str) -> Schedule {
        Schedule {
            days: days.to_vec(),
            from: from.into(),
            to: to.into(),
            ..Schedule::default()
        }
    }

    // The settings window decides the same way: see `schedule.test.ts`.
    #[test]
    fn schedules_cover_their_days_and_times() {
        for (days, from, to, now, expected) in [
            (&[1, 2][..], "09:00", "17:00", at(1, "09:00"), true),
            (&[1, 2], "09:00", "17:00", at(2, "16:59"), true),
            (&[1, 2], "09:00", "17:00", at(1, "17:00"), false),
            (&[1, 2], "09:00", "17:00", at(3, "10:00"), false),
            (&[5], "22:00", "02:00", at(5, "23:00"), true),
            (&[5], "22:00", "02:00", at(6, "01:59"), true),
            (&[5], "22:00", "02:00", at(5, "01:00"), false),
            (&[7], "22:00", "02:00", at(1, "01:00"), true),
            (&[3], "00:00", "00:00", at(3, "12:00"), true),
            (&[3], "00:00", "00:00", at(4, "00:00"), false),
            (&[], "00:00", "23:59", at(1, "12:00"), false),
            (&[1], "25:00", "26:00", at(1, "12:00"), false),
            (&[1], "", "17:00", at(1, "12:00"), false),
        ] {
            let schedule = schedule(days, from, to);
            assert_eq!(schedule.covers(now), expected, "{days:?} {from} {now:?}");
        }
    }

    #[test]
    fn dates_limit_a_schedule() {
        let every = [1, 2, 3, 4, 5, 6, 7];
        for (first, last, now, expected) in [
            ("2026-12-29", "", at(1, "23:00"), false),
            ("2026-12-29", "", at(2, "23:00"), true),
            ("", "2026-12-29", at(2, "23:30"), true),
            // The night that began on the last day is part of it.
            ("", "2026-12-29", at(3, "01:00"), true),
            ("", "2026-12-29", at(3, "23:00"), false),
            ("2026-12-29", "", at(2, "01:00"), false),
            ("2026-12-29", "2026-12-29", at(2, "22:00"), true),
            ("2026-02-30", "", at(2, "23:00"), false),
            ("", "soon", at(2, "23:00"), false),
        ] {
            let schedule = Schedule {
                first_day: first.into(),
                last_day: last.into(),
                ..schedule(&every, "22:00", "02:00")
            };
            assert_eq!(schedule.covers(now), expected, "{first} {last} {now:?}");
        }
    }

    #[test]
    fn knows_when_it_begins_or_ends_next() {
        let every = [1, 2, 3, 4, 5, 6, 7];
        let next = |s: &Schedule, now: Moment| s.next_change(now.total());
        let is = |now: Moment| Some(now.total());
        let work = schedule(&[1, 2], "09:00", "17:00");
        assert_eq!(next(&work, at(1, "08:59")), is(at(1, "09:00")));
        assert_eq!(next(&work, at(1, "09:00")), is(at(1, "17:00")));
        assert_eq!(next(&work, at(2, "17:00")), is(at(8, "09:00")));
        let night = schedule(&[5], "22:00", "02:00");
        assert_eq!(next(&night, at(6, "01:00")), is(at(6, "02:00")));
        assert_eq!(next(&night, at(6, "02:00")), is(at(12, "22:00")));
        // Days that follow each other are one.
        let days = schedule(&[1, 2], "00:00", "00:00");
        assert_eq!(next(&days, at(1, "12:00")), is(at(3, "00:00")));
        let always = schedule(&every, "00:00", "00:00");
        assert_eq!(next(&always, at(1, "12:00")), None);
        let until = Schedule {
            first_day: "2027-01-20".into(),
            last_day: "2027-02-20".into(),
            ..always
        };
        let day = |text: &str| Some(day_number(text).unwrap() * i64::from(MINUTES_PER_DAY));
        assert_eq!(next(&until, at(1, "12:00")), day("2027-01-20"));
        let begun = day("2027-01-21").unwrap();
        assert_eq!(until.next_change(begun), day("2027-02-21"));
        assert_eq!(until.next_change(day("2027-02-21").unwrap()), None);
        assert_eq!(next(&schedule(&[1], "", "17:00"), at(1, "12:00")), None);
        assert_eq!(next(&schedule(&[], "09:00", "17:00"), at(1, "12:00")), None);
    }

    #[test]
    fn dates_are_counted_right() {
        assert_eq!(day_number("1970-01-01"), Some(0));
        assert_eq!(day_number("2000-03-01"), Some(11_017));
        assert_eq!(day_number("2026-12-30"), Some(20_817));
        assert_eq!(weekday(0), 4);
        assert_eq!(weekday(day_number("2026-12-30").unwrap()), 3);
        for bad in ["2026-13-01", "2027-02-29", "2026-12", "x", "", "1900-01-01"] {
            assert_eq!(day_number(bad), None, "{bad}");
        }
    }

    #[test]
    fn says_why_it_can_never_be_on() {
        let good = schedule(&[1], "09:00", "17:00");
        assert_eq!(good.problem(), None);
        let with = |first: &str, last: &str| Schedule {
            first_day: first.into(),
            last_day: last.into(),
            ..good.clone()
        };
        assert_eq!(with("2026-12-30", "2026-12-30").problem(), None);
        for bad in [
            schedule(&[], "09:00", "17:00"),
            schedule(&[8], "09:00", "17:00"),
            schedule(&[1], "", "17:00"),
            with("2026-12-31", "2026-12-30"),
            with("tomorrow", ""),
        ] {
            assert!(bad.problem().is_some(), "{bad:?}");
        }
    }
}
