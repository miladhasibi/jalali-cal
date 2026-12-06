use std::collections::BTreeSet;
use std::env;
use std::fs::{self, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Deserialize;

use crate::jalali::Month;

// FarsiUI publishes the University of Tehran Calendar Center's holiday dates by year.
const API: &str = "https://raw.githubusercontent.com/MiladJoodi/FarsiUI/main/calendar/years";
type YearHolidays = BTreeSet<(usize, i64)>;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HolidayCalendar {
    year: u32,
    schema_version: u32,
    items: Vec<Holiday>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Holiday {
    date: String,
    is_holiday: bool,
}

pub(crate) fn for_month(month: Month) -> io::Result<BTreeSet<i64>> {
    let days = load_year(&cache_directory()?, month.year, fetch_year)?;
    Ok(days
        .into_iter()
        .filter_map(|(index, day)| (index == month.index).then_some(day))
        .collect())
}

fn cache_directory() -> io::Result<PathBuf> {
    let executable = env::current_exe()?;
    let executable_dir = executable
        .parent()
        .ok_or_else(|| io::Error::other("could not locate the executable directory"))?;
    // Cargo places debug and release executables under target. Keep the cache above it.
    let app_dir = executable_dir
        .parent()
        .filter(|directory| directory.ends_with("target"))
        .and_then(Path::parent)
        .unwrap_or(executable_dir);
    Ok(app_dir.join(".cache").join("holidays"))
}

fn load_year(
    cache_dir: &Path,
    year: i64,
    fetch: impl FnOnce(i64) -> io::Result<Vec<u8>>,
) -> io::Result<YearHolidays> {
    let path = cache_dir.join(format!("{year}.json"));
    if let Some(days) = read_cache(&path, year) {
        return Ok(days);
    }

    fs::create_dir_all(cache_dir)?;
    let lock = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(path.with_extension("lock"))?;
    lock.lock()?;
    if let Some(days) = read_cache(&path, year) {
        return Ok(days);
    }

    let body = fetch(year)?;
    let days = parse_holidays(&body, year)?;
    let temporary = path.with_extension("tmp");
    if let Err(error) = fs::write(&temporary, body).and_then(|()| fs::rename(&temporary, &path)) {
        let _ = fs::remove_file(temporary);
        eprintln!("Could not cache holidays for {year}: {error}");
    }
    Ok(days)
}

fn read_cache(path: &Path, year: i64) -> Option<YearHolidays> {
    let bytes = fs::read(path).ok()?;
    parse_holidays(&bytes, year).ok()
}

fn fetch_year(year: i64) -> io::Result<Vec<u8>> {
    let agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(5)))
        .build()
        .new_agent();
    agent
        .get(format!("{API}/{year}/holidays.json"))
        .header("Accept", "application/json")
        .call()
        .map_err(io::Error::other)?
        .body_mut()
        .with_config()
        .limit(256 * 1024)
        .read_to_vec()
        .map_err(io::Error::other)
}

fn parse_holidays(bytes: &[u8], year: i64) -> io::Result<YearHolidays> {
    let calendar: HolidayCalendar = serde_json::from_slice(bytes)?;
    if calendar.schema_version != 1 || i64::from(calendar.year) != year {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "holiday data has an unexpected schema or year",
        ));
    }

    let days: YearHolidays = calendar
        .items
        .iter()
        .filter(|holiday| holiday.is_holiday)
        .map(|holiday| {
            parse_date(&holiday.date, calendar.year).ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    "holiday data has an invalid date",
                )
            })
        })
        .collect::<io::Result<_>>()?;
    if days.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "holiday data has no official holidays",
        ));
    }
    Ok(days)
}

fn parse_date(date: &str, year: u32) -> Option<(usize, i64)> {
    let (date_year, rest) = date.split_once('-')?;
    let (month, day) = rest.split_once('-')?;
    if date_year.parse::<u32>().ok()? != year {
        return None;
    }
    let month = Month::new(year, month.parse().ok()?)?;
    let day = day.parse().ok()?;
    (1..=month.days_in_month())
        .contains(&day)
        .then_some((month.index, day))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_directory(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("test-holidays-{}-{name}", std::process::id()))
    }

    fn sample(year: i64) -> Vec<u8> {
        serde_json::json!({
            "year": year,
            "schemaVersion": 1,
            "items": [
                {"date": format!("{year}-01-01"), "isHoliday": true},
                {"date": format!("{year}-01-01"), "isHoliday": true},
                {"date": format!("{year}-01-02"), "isHoliday": false},
                {"date": format!("{year}-11-22"), "isHoliday": true}
            ]
        })
        .to_string()
        .into_bytes()
    }

    #[test]
    fn caches_the_whole_year_once_and_fetches_other_years_separately() {
        let path = test_directory("years");
        let expected = BTreeSet::from([(0, 1), (10, 22)]);
        assert_eq!(
            load_year(&path, 1405, |year| Ok(sample(year))).unwrap(),
            expected
        );
        assert_eq!(
            load_year(&path, 1405, |_| panic!("the year is cached")).unwrap(),
            expected
        );
        assert_eq!(
            load_year(&path, 1404, |year| Ok(sample(year))).unwrap(),
            expected
        );
        assert!(path.join("1405.json").exists());
        assert!(path.join("1404.json").exists());
        fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn retries_after_failure_and_replaces_invalid_cache() {
        let path = test_directory("retry");
        assert!(load_year(&path, 1405, |_| Err(io::Error::other("offline"))).is_err());
        assert!(load_year(&path, 1405, |_| Ok(sample(1404))).is_err());
        assert!(!path.join("1405.json").exists());

        fs::write(path.join("1405.json"), b"incomplete").unwrap();
        let days = load_year(&path, 1405, |year| Ok(sample(year))).unwrap();
        assert_eq!(read_cache(&path.join("1405.json"), 1405), Some(days));
        fs::remove_dir_all(path).unwrap();
    }
}
