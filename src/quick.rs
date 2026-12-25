//! Understands a quick reminder such as "call Sam in 10 min", "tomorrow 9am" or "Sunday 5pm".

use crate::date::{Date, Now, MONTHS};

/// A moment, to the minute.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct When {
    pub date: Date,
    pub minutes: u32,
}

const DAY: i64 = 24 * 60;
/// Used when a day is named without a time.
const MORNING: u32 = 9 * 60;
const EVENING: u32 = 20 * 60;
const WEEKDAYS: [&str; 7] = ["saturday", "sunday", "monday", "tuesday", "wednesday", "thursday", "friday"];

impl When {
    fn total(self) -> i64 {
        self.date.0 * DAY + self.minutes as i64
    }

    fn from_total(t: i64) -> When {
        When { date: Date(t.div_euclid(DAY)), minutes: t.rem_euclid(DAY) as u32 }
    }

    pub fn after(now: Now, minutes: i64) -> When {
        When::from_total(now.date.0 * DAY + now.minutes() as i64 + minutes)
    }

    pub fn tomorrow(now: Now) -> When {
        When { date: now.date.add(1), minutes: MORNING }
    }

    pub fn iso(self) -> String {
        format!("{}T{:02}:{:02}", self.date.iso(), self.minutes / 60, self.minutes % 60)
    }

    pub fn parse(s: &str) -> Option<When> {
        let date = Date::parse(s)?;
        let (h, m) = s.get(11..16)?.split_once(':')?;
        Some(When { date, minutes: h.parse::<u32>().ok()? * 60 + m.parse::<u32>().ok()? })
    }

    pub fn is_due(self, now: Now) -> bool {
        self.total() <= now.date.0 * DAY + now.minutes() as i64
    }

    /// "today 17:00", "tomorrow 09:00" or "Sun 27 Dec 17:00".
    pub fn label(self, today: Date) -> String {
        let time = format!("{:02}:{:02}", self.minutes / 60, self.minutes % 60);
        match self.date.0 - today.0 {
            0 => format!("today {time}"),
            1 => format!("tomorrow {time}"),
            _ => {
                let (_, m, d) = self.date.ymd();
                let day = &WEEKDAYS[self.date.week_index() as usize][..3];
                format!("{}{} {d} {} {time}", day[..1].to_uppercase(), &day[1..], MONTHS[m as usize - 1])
            }
        }
    }
}

/// "10", "10m", "10min" -> (number, unit), where the unit may be the next word.
fn split_number(word: &str) -> Option<(u32, &str)> {
    let end = word.find(|c: char| !c.is_ascii_digit()).unwrap_or(word.len());
    Some((word[..end].parse().ok()?, &word[end..]))
}

fn unit_minutes(unit: &str) -> Option<i64> {
    Some(match unit {
        "m" | "min" | "mins" | "minute" | "minutes" => 1,
        "h" | "hr" | "hrs" | "hour" | "hours" => 60,
        "d" | "day" | "days" => DAY,
        "w" | "week" | "weeks" => 7 * DAY,
        _ => return None,
    })
}

/// "9am", "17:00", "5.30pm" -> minutes after midnight. A bare number counts only if `bare`.
fn clock(word: &str, next: Option<&str>, bare: bool) -> Option<(u32, usize)> {
    let (hour, mut rest) = split_number(word)?;
    let mut minute = 0;
    let mut colon = false;
    if let Some(after) = rest.strip_prefix([':', '.']) {
        let (m, tail) = split_number(after)?;
        if after.len() - tail.len() != 2 {
            return None;
        }
        (minute, rest, colon) = (m, tail, true);
    }
    let mut used = 1;
    let mut half = rest;
    if half.is_empty() {
        if let Some(n @ ("am" | "pm")) = next {
            (half, used) = (n, 2);
        }
    }
    let mut h = hour;
    match half {
        "am" | "pm" if h == 0 || h > 12 => return None,
        "am" => h %= 12,
        "pm" => h = h % 12 + 12,
        "" if colon || bare => {}
        _ => return None,
    }
    (h < 24 && minute < 60).then_some((h * 60 + minute, used))
}

/// Splits the text into what to remind about and when. `None` means no time was found.
pub fn parse(text: &str, now: Now) -> (String, Option<When>) {
    let words: Vec<&str> = text.split_whitespace().collect();
    let low: Vec<String> = words.iter().map(|w| w.to_lowercase().trim_end_matches([',', '.']).to_string()).collect();
    let mut used = vec![false; words.len()];
    let (mut offset, mut date, mut time) = (None::<i64>, None::<Date>, None::<u32>);
    let mut evening = false;
    let mut by_weekday = false;
    let mut i = 0;
    while i < words.len() {
        let w = low[i].as_str();
        // "in 10 minutes", "in 2h", or just "10m"
        let start = if w == "in" { i + 1 } else { i };
        if let Some((n, attached)) = low.get(start).and_then(|x| split_number(x)) {
            let (unit, end) = if attached.is_empty() {
                (low.get(start + 1).and_then(|u| unit_minutes(u)), start + 2)
            } else {
                (unit_minutes(attached), start + 1)
            };
            // Without "in", only the whole text may be a length of time ("10 min").
            if let Some(unit) = unit.filter(|_| w == "in" || (i == 0 && end == words.len())) {
                offset = Some(n.min(10_000) as i64 * unit);
                used[i..end].iter_mut().for_each(|u| *u = true);
                i = end;
                continue;
            }
        }
        let lead = w == "at" || w == "on";
        let at = if lead { i + 1 } else { i };
        let Some(word) = low.get(at).map(String::as_str) else { break };
        let mut end = None;
        if matches!(word, "today" | "tonight") {
            date = Some(now.date);
            evening |= word == "tonight";
            end = Some(at + 1);
        } else if matches!(word, "tomorrow" | "tmrw" | "tmr") {
            date = Some(now.date.add(1));
            end = Some(at + 1);
        } else if let Some(d) = WEEKDAYS.iter().position(|d| word == *d || (word.len() == 3 && d.starts_with(word) && word != "sat" && word != "sun")) {
            let ahead = (d as i64 - now.date.week_index()).rem_euclid(7);
            date = Some(now.date.add(ahead));
            by_weekday = true;
            end = Some(at + 1);
        } else if let Some((minutes, n)) = clock(word, low.get(at + 1).map(String::as_str), w == "at") {
            time = Some(minutes);
            end = Some(at + n);
        }
        match end {
            Some(end) => {
                used[i..end].iter_mut().for_each(|u| *u = true);
                i = end;
            }
            None => i += 1,
        }
    }
    let title: Vec<&str> = words.iter().zip(&used).filter(|(_, u)| !**u).map(|(w, _)| *w).collect();
    let when = if let Some(minutes) = offset {
        Some(When::after(now, minutes))
    } else {
        let time = time.or(evening.then_some(EVENING));
        match (date, time) {
            (None, None) => None,
            (None, Some(t)) => {
                // A time that has passed means tomorrow.
                let day = if t > now.minutes() { now.date } else { now.date.add(1) };
                Some(When { date: day, minutes: t })
            }
            (Some(d), t) => {
                let mut when = When { date: d, minutes: t.unwrap_or(MORNING) };
                if when.is_due(now) {
                    // "Friday" said on a Friday afternoon means next week; "today" means soon.
                    when = if by_weekday {
                        When { date: d.add(7), ..when }
                    } else if t.is_none() {
                        When::after(now, 60)
                    } else {
                        When { date: d.add(1), ..when }
                    };
                }
                Some(when)
            }
        }
    };
    (title.join(" "), when)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Friday 25 December 2026, 14:05.
    fn now() -> Now {
        Now { date: Date::parse("2026-12-25").unwrap(), hour: 14, minute: 5, second: 0 }
    }

    fn check(text: &str, title: &str, when: &str) {
        let (t, w) = parse(text, now());
        assert_eq!((t.as_str(), w.map(When::iso).as_deref()), (title, Some(when)), "{text}");
    }

    #[test]
    fn lengths_of_time() {
        check("call Sam in 10 min", "call Sam", "2026-12-25T14:15");
        check("in 2h stretch", "stretch", "2026-12-25T16:05");
        check("10 minutes", "", "2026-12-25T14:15");
        check("water the plants in 3 days", "water the plants", "2026-12-28T14:05");
        check("in 10 hours", "", "2026-12-26T00:05");
    }

    #[test]
    fn days_and_times() {
        check("tomorrow 9am dentist", "dentist", "2026-12-26T09:00");
        check("Sunday at 5pm football", "football", "2026-12-27T17:00");
        check("pay rent on monday", "pay rent", "2026-12-28T09:00");
        check("at 5 pm tea", "tea", "2026-12-25T17:00");
        check("standup 9:30", "standup", "2026-12-26T09:30");
        check("tonight read", "read", "2026-12-25T20:00");
        check("friday 1pm review", "review", "2027-01-01T13:00");
    }

    #[test]
    fn ordinary_numbers_stay_in_the_title() {
        assert_eq!(parse("buy 3 eggs", now()), ("buy 3 eggs".into(), None));
        assert_eq!(parse("I sat down in 2 minds", now()).1, None);
    }

    #[test]
    fn labels_and_round_trips() {
        let w = When::parse("2026-12-27T17:00").unwrap();
        assert_eq!(w.label(now().date), "Sun 27 Dec 17:00");
        assert_eq!(When::tomorrow(now()).label(now().date), "tomorrow 09:00");
        assert!(!w.is_due(now()));
    }
}
