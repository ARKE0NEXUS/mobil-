//! Short dates and times the way people read them, in Turkish and English.

use chrono::{DateTime, Datelike, Local, TimeZone};

const ENGLISH: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
const TURKISH: [&str; 12] = [
    "Oca", "Şub", "Mar", "Nis", "May", "Haz", "Tem", "Ağu", "Eyl", "Eki", "Kas", "Ara",
];

pub fn local(seconds: u64) -> DateTime<Local> {
    i64::try_from(seconds)
        .ok()
        .and_then(|seconds| Local.timestamp_opt(seconds, 0).single())
        .unwrap_or_default()
}

pub fn clock<Z: TimeZone>(time: &DateTime<Z>) -> String {
    let time = time.naive_local();
    time.format("%H:%M").to_string()
}

/// "Today", "Yesterday", "29 Dec" or "29.12.2025"
pub fn day<Z: TimeZone>(time: &DateTime<Z>, now: &DateTime<Z>, turkish: bool) -> String {
    let (date, today) = (time.naive_local().date(), now.naive_local().date());
    let months = if turkish { TURKISH } else { ENGLISH };
    if date == today {
        if turkish { "Bugün" } else { "Today" }.into()
    } else if Some(date) == today.pred_opt() {
        if turkish { "Dün" } else { "Yesterday" }.into()
    } else if date.year() == today.year() {
        format!("{} {}", date.day(), months[date.month0() as usize])
    } else {
        date.format("%d.%m.%Y").to_string()
    }
}

/// The time for today, else the day
pub fn short<Z: TimeZone>(time: &DateTime<Z>, now: &DateTime<Z>, turkish: bool) -> String {
    if time.naive_local().date() == now.naive_local().date() {
        clock(time)
    } else {
        day(time, now, turkish)
    }
}

/// "1:05" or "1:02:05"
pub fn duration(seconds: u32) -> String {
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;

    #[test]
    fn dates_are_relative_to_the_local_day() {
        let zone = FixedOffset::east_opt(3 * 3600).unwrap();
        let at = |y, m, d, h, min| zone.with_ymd_and_hms(y, m, d, h, min, 0).unwrap();
        let now = at(2026, 1, 1, 0, 30);
        assert_eq!(short(&at(2026, 1, 1, 0, 5), &now, true), "00:05");
        assert_eq!(day(&at(2026, 1, 1, 0, 5), &now, true), "Bugün");
        assert_eq!(short(&at(2025, 12, 31, 23, 59), &now, true), "Dün");
        assert_eq!(short(&at(2025, 12, 30, 9, 0), &now, true), "30.12.2025");
        let later = at(2026, 8, 20, 9, 0);
        assert_eq!(short(&at(2026, 8, 3, 9, 0), &later, true), "3 Ağu");
        assert_eq!(short(&at(2026, 8, 3, 9, 0), &later, false), "3 Aug");
    }

    #[test]
    fn durations() {
        assert_eq!(duration(0), "0:00");
        assert_eq!(duration(65), "1:05");
        assert_eq!(duration(3725), "1:02:05");
    }
}
