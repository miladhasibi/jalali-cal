const PERSIAN_EPOCH: i64 = 1_948_320;
const MONTH_STARTS: [i64; 12] = [0, 31, 62, 93, 124, 155, 186, 216, 246, 276, 306, 336];

// JavaScript Date permits up to 100 million days after the Unix epoch.
const LAST_SUPPORTED_JULIAN_DAY: i64 = 2_440_588 + 100_000_000;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Month {
    pub(crate) year: i64,
    pub(crate) index: usize,
}

impl Month {
    pub(crate) fn new(year: u32, number: u32) -> Option<Self> {
        if year == 0 || !(1..=12).contains(&number) {
            return None;
        }

        let month = Self {
            year: i64::from(year),
            index: (number - 1) as usize,
        };
        let last_day = month.first_julian_day() + month.days_in_month() - 1;
        (last_day <= LAST_SUPPORTED_JULIAN_DAY).then_some(month)
    }

    pub(crate) fn first_julian_day(self) -> i64 {
        PERSIAN_EPOCH + days_before_year(self.year) + MONTH_STARTS[self.index]
    }

    pub(crate) fn days_in_month(self) -> i64 {
        let end = MONTH_STARTS
            .get(self.index + 1)
            .copied()
            .unwrap_or_else(|| days_before_year(self.year + 1) - days_before_year(self.year));
        end - MONTH_STARTS[self.index]
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Date {
    pub(crate) month: Month,
    pub(crate) day: i64,
}

impl Date {
    pub(crate) fn from_gregorian(year: i64, month: i64, day: i64) -> Self {
        let january_or_february = (month - 14) / 12;
        let julian_day = 1461 * (year + 4800 + january_or_february) / 4
            + 367 * (month - 2 - 12 * january_or_february) / 12
            - 3 * ((year + 4900 + january_or_february) / 100) / 4
            + day
            - 32075;
        let days_since_epoch = julian_day - PERSIAN_EPOCH;

        // The 33-year cycle has 12,053 days. Correct the year at the boundary.
        let mut year = 1 + (33 * days_since_epoch + 3) / 12_053;
        let mut day_of_year = days_since_epoch - days_before_year(year);
        if day_of_year < 0 {
            year -= 1;
            day_of_year = days_since_epoch - days_before_year(year);
        }

        let index = if day_of_year < MONTH_STARTS[6] {
            day_of_year / 31
        } else {
            (day_of_year - 6) / 30
        } as usize;
        Self {
            month: Month { year, index },
            day: day_of_year - MONTH_STARTS[index] + 1,
        }
    }
}

// The leap-day count follows the same 33-year calculation as date-fns-jalali.
fn days_before_year(year: i64) -> i64 {
    365 * (year - 1) + (8 * year + 21) / 33
}
