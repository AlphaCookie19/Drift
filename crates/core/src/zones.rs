//! Places for the second clock.

pub struct Zone {
    /// How Windows calls it, which is also what is kept in the settings.
    pub key: &'static str,
    /// For the bar.
    pub short: &'static str,
    pub name: &'static str,
}
const fn z(key: &'static str, short: &'static str, name: &'static str) -> Zone {
    Zone { key, short, name }
}
/// From west to east.
pub const ALL: [Zone; 16] = [
    z("Pacific Standard Time", "LA", "US West (Los Angeles)"),
    z("Central Standard Time", "CHI", "US Central (Chicago)"),
    z("Eastern Standard Time", "NY", "US East (New York)"),
    z("E. South America Standard Time", "BR", "Brazil (São Paulo)"),
    z("GMT Standard Time", "UK", "UK (London)"),
    z("W. Europe Standard Time", "EU", "Central Europe (Berlin)"),
    z("South Africa Standard Time", "SA", "South Africa (Johannesburg)"),
    z("GTB Standard Time", "GR", "Eastern Europe (Athens)"),
    z("Arabian Standard Time", "UAE", "UAE (Dubai)"),
    z("India Standard Time", "IN", "India (Delhi)"),
    z("SE Asia Standard Time", "TH", "Thailand (Bangkok)"),
    z("Singapore Standard Time", "SG", "Singapore and Philippines"),
    z("Tokyo Standard Time", "JP", "Japan (Tokyo)"),
    z("AUS Eastern Standard Time", "SYD", "Australia (Sydney)"),
    z("New Zealand Standard Time", "NZ", "New Zealand (Auckland)"),
    z("UTC", "UTC", "UTC"),
];
pub fn find(key: &str) -> Option<&'static Zone> {
    ALL.iter().find(|z| z.key == key)
}

/// Whether the office at the second clock is open.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Office {
    Open,
    /// A working day, but it is closed, and somebody here is at the computer all the same: too early or too late.
    Overtime,
    Closed,
}
/// So many hours after closing it still is the evening of that day, also into Saturday.
const LATE: i64 = 6;

/// `there` is the time at the office in seconds; it is open from `start` to `end` o'clock, Monday to Friday.
pub fn office(there: i64, start: u8, end: u8, active: bool) -> Office {
    let day = |t: i64| crate::date::Date::of(t).weekday() < 5;
    let (hour, start, end) = (crate::date::minutes(there) / 60, start as i64, end as i64);
    if day(there) && (start..end).contains(&hour) {
        return Office::Open;
    }
    let closed = there - end * 3600;
    let late = day(closed) && crate::date::minutes(closed) / 60 < LATE;
    if active && (day(there) || late) {
        Office::Overtime
    } else {
        Office::Closed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::date::Date;
    #[test]
    fn office_hours() {
        // 2026-12-28 is a Monday.
        let at = |d: u8, h: i64| office(Date::new(2026, 12, d).at(h * 60), 9, 17, true);
        assert_eq!((at(28, 8), at(28, 9), at(28, 16), at(28, 17)), (Office::Overtime, Office::Open, Office::Open, Office::Overtime));
        assert_eq!((at(28, 0), at(28, 23)), (Office::Overtime, Office::Overtime));
        assert_eq!((at(26, 12), at(27, 18)), (Office::Closed, Office::Closed));
        assert_eq!(office(Date::new(2026, 12, 28).at(18 * 60), 9, 17, false), Office::Closed);
        // Open until 22:00 on Friday: at one on Saturday it is still that evening.
        assert_eq!(office(Date::new(2026, 12, 26).at(60), 9, 22, true), Office::Overtime);
    }
    #[test]
    fn every_place_is_there_once() {
        for z in &super::ALL {
            assert_eq!(super::ALL.iter().filter(|o| o.key == z.key || o.short == z.short).count(), 1, "{}", z.name);
        }
        assert_eq!(super::find("GMT Standard Time").unwrap().short, "UK");
        assert!(super::find("").is_none());
    }
}
