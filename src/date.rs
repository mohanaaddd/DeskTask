//! Just enough calendar maths, so no date library is needed.

/// A calendar day, stored as days since 1970-01-01.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Date(pub i64);

impl Date {
    pub fn new(y: i64, m: u32, d: u32) -> Date {
        let y = if m <= 2 { y - 1 } else { y };
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let mp = (m as i64 + 9) % 12;
        let doy = (153 * mp + 2) / 5 + d as i64 - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        Date(era * 146097 + doe - 719468)
    }

    pub fn ymd(self) -> (i64, u32, u32) {
        let z = self.0 + 719468;
        let era = z.div_euclid(146097);
        let doe = z - era * 146097;
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
        let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
        (if m <= 2 { yoe + era * 400 + 1 } else { yoe + era * 400 }, m, d)
    }

    /// Parses the first ten characters of an ISO date or date-time.
    pub fn parse(s: &str) -> Option<Date> {
        let s = s.get(..10)?;
        let mut it = s.split('-');
        let y: i64 = it.next()?.parse().ok()?;
        let m: u32 = it.next()?.parse().ok()?;
        let d: u32 = it.next()?.parse().ok()?;
        ((1..=12).contains(&m) && (1..=31).contains(&d)).then(|| Date::new(y, m, d))
    }

    pub fn iso(self) -> String {
        let (y, m, d) = self.ymd();
        format!("{y:04}-{m:02}-{d:02}")
    }

    pub fn add(self, days: i64) -> Date {
        Date(self.0 + days)
    }

    /// Saturday = 0 .. Friday = 6 (weeks run Saturday to Friday).
    pub fn week_index(self) -> i64 {
        // 1970-01-01 was a Thursday, which is index 5.
        (self.0 + 5).rem_euclid(7)
    }

    pub fn week_start(self) -> Date {
        self.add(-self.week_index())
    }
}

pub const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// A local date and time.
#[derive(Clone, Copy)]
pub struct Now {
    pub date: Date,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

impl Now {
    pub fn iso(&self) -> String {
        format!("{}T{:02}:{:02}:{:02}", self.date.iso(), self.hour, self.minute, self.second)
    }

    pub fn minutes(&self) -> u32 {
        self.hour * 60 + self.minute
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        for n in -1000..40000 {
            let (y, m, d) = Date(n).ymd();
            assert_eq!(Date::new(y, m, d), Date(n));
        }
    }

    #[test]
    fn weeks_start_on_saturday() {
        let thursday = Date::parse("2026-12-24").unwrap();
        assert_eq!(thursday.week_index(), 5);
        assert_eq!(thursday.week_start().iso(), "2026-12-19");
    }
}
