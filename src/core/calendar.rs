//! Month arithmetic for the calendar on the Time page.

/// `month` is 1..=12.
pub fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        4 | 6 | 9 | 11 => 30,
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        _ => 31,
    }
}

/// Day of the week, 0 = Sunday (Sakamoto's method).
pub fn weekday(year: i32, month: u32, day: u32) -> u32 {
    const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if month < 3 { year - 1 } else { year };
    (y + y / 4 - y / 100 + y / 400 + T[(month - 1) as usize] + day as i32).rem_euclid(7) as u32
}

/// The month `offset` months away from `year`/`month`.
pub fn shift(year: i32, month: u32, offset: i32) -> (i32, u32) {
    let m = year * 12 + month as i32 - 1 + offset;
    (m.div_euclid(12), m.rem_euclid(12) as u32 + 1)
}

/// Empty cells before the 1st when weeks start on `first_day` (0 = Sunday).
pub fn lead(year: i32, month: u32, first_day: u32) -> u32 {
    (weekday(year, month, 1) + 7 - first_day) % 7
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_dates() {
        assert_eq!(weekday(2026, 12, 19), 6); // Saturday
        assert_eq!(weekday(2000, 2, 29), 2); // Tuesday
        assert_eq!(weekday(2027, 1, 1), 5); // Friday
    }

    #[test]
    fn leap_years() {
        assert_eq!(days_in_month(2024, 2), 29);
        assert_eq!(days_in_month(1900, 2), 28);
        assert_eq!(days_in_month(2000, 2), 29);
        assert_eq!(days_in_month(2026, 12), 31);
    }

    #[test]
    fn months_roll_over_years() {
        assert_eq!(shift(2026, 12, 1), (2027, 1));
        assert_eq!(shift(2026, 1, -1), (2025, 12));
        assert_eq!(shift(2026, 6, -18), (2024, 12));
    }

    #[test]
    fn every_month_fits_six_weeks() {
        // December 2026 starts on a Tuesday.
        assert_eq!(lead(2026, 12, 0), 2);
        assert_eq!(lead(2026, 12, 1), 1);
        assert_eq!(lead(2026, 12, 6), 3);
        for first in 0..7 {
            for m in 0..48 {
                let (y, m) = shift(2026, 1, m);
                assert!(lead(y, m, first) + days_in_month(y, m) <= 42);
            }
        }
    }
}
