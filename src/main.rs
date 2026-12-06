mod holidays;
mod jalali;
mod local_date;

use std::collections::BTreeSet;
use std::env;
use std::ffi::{OsStr, OsString};
use std::io::{self, IsTerminal};
use std::process::{Command, ExitCode};

use jalali::{Date, Month};

const MONTH_NAMES: [&str; 12] = [
    "Farvardin",
    "Ordibehesht",
    "Khordad",
    "Tir",
    "Mordad",
    "Sharivar",
    "Mehr",
    "Aban",
    "Azar",
    "Day",
    "Bahman",
    "Esfand",
];

const WEEKDAY_NAMES: [&str; 7] = ["Fri", "Thu", "Wed", "Tue", "Mon", "Sun", "Sat"];
const DAYS_PER_WEEK: i64 = WEEKDAY_NAMES.len() as i64;

fn main() -> ExitCode {
    let Some(today) = local_date::today() else {
        eprintln!("Could not read the local date.");
        return ExitCode::FAILURE;
    };

    let args: Vec<_> = env::args_os().skip(1).collect();
    let Some(month) = requested_month(&args, today.month) else {
        eprintln!("Enter a valid Jalali year and a month number (1 to 12).");
        eprintln!("cal 1405 9");
        return ExitCode::FAILURE;
    };

    let holidays = holidays::for_month(month).unwrap_or_else(|error| {
        eprintln!("Holidays for {} are unavailable: {error}", month.year);
        BTreeSet::new()
    });
    print_month(month, today, &holidays);
    ExitCode::SUCCESS
}

fn requested_month(args: &[OsString], today: Month) -> Option<Month> {
    match args {
        [] => Some(today),
        [year, month] => Month::new(parse_digits(year)?, parse_digits(month)?),
        _ => None,
    }
}

fn parse_digits(arg: &OsStr) -> Option<u32> {
    let text = arg.to_str()?;
    if !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

fn print_month(month: Month, today: Date, holidays: &BTreeSet<i64>) {
    println!("{} {:04}", MONTH_NAMES[month.index], month.year);
    print_row(WEEKDAY_NAMES.map(|name| (name, None)));

    // Julian day zero is a Monday. The calendar's first column starts on Saturday.
    let first_column = (month.first_julian_day() + 2).rem_euclid(DAYS_PER_WEEK);
    let last_day = month.days_in_month();
    let color = holiday_color();
    let mut week_start = 1 - first_column;
    while week_start <= last_day {
        let days = (week_start..week_start + DAYS_PER_WEEK).rev();
        print_row(days.map(|day| {
            let label = if day < 1 || day > last_day {
                String::new()
            } else if month == today.month && day == today.day {
                format!("[{day}]")
            } else {
                day.to_string()
            };
            (label, color.filter(|_| holidays.contains(&day)))
        }));
        week_start += DAYS_PER_WEEK;
    }
}

fn holiday_color() -> Option<&'static str> {
    if !io::stdout().is_terminal() || env::var_os("NO_COLOR").is_some() {
        return None;
    }

    let term = env::var("TERM").unwrap_or_default();
    if matches!(term.as_str(), "dumb" | "vt52" | "vt100" | "vt102" | "vt220") {
        return None;
    }

    // Multiplexers and the Linux console can inherit COLORTERM from another terminal.
    let uses_term_profile = matches!(
        term.split('-').next(),
        Some("ansi" | "linux" | "screen" | "tmux")
    );
    let supports_rgb = term.ends_with("-direct")
        || term.ends_with("-truecolor")
        || matches!(
            term.as_str(),
            "alacritty" | "foot" | "ghostty" | "wezterm" | "xterm-ghostty" | "xterm-kitty"
        )
        || (!uses_term_profile
            && matches!(env::var("COLORTERM").as_deref(), Ok("truecolor" | "24bit")));

    let colors = if supports_rgb {
        16_777_216
    } else if term.split('-').any(|part| part == "256color") {
        256
    } else {
        terminfo_colors().unwrap_or(8)
    };

    match colors {
        16_777_216.. => Some("\x1b[38;2;255;95;95m"),
        // Index 203 is the same red in the xterm color cube.
        256.. => Some("\x1b[38;5;203m"),
        8.. => Some("\x1b[31m"),
        _ => None,
    }
}

fn terminfo_colors() -> Option<i32> {
    let output = Command::new("tput").arg("colors").output().ok()?;
    if !output.status.success() {
        return None;
    }
    std::str::from_utf8(&output.stdout)
        .ok()?
        .trim()
        .parse()
        .ok()
}

fn print_row<T: AsRef<str>>(cells: impl IntoIterator<Item = (T, Option<&'static str>)>) {
    let row = cells
        .into_iter()
        .map(|(label, color)| format_cell(label.as_ref(), color))
        .collect::<Vec<_>>()
        .join("  ");
    println!("{}", row.trim_end());
}

fn format_cell(label: &str, color: Option<&str>) -> String {
    let padding = 4 - label.len();
    let left = padding / 2;
    let right = padding - left;
    let (start, reset) = color.map_or(("", ""), |start| (start, "\x1b[0m"));
    format!("{:left$}{start}{label}{reset}{:right$}", "", "")
}
