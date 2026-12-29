use crate::immich::{Asset, Result};
use chrono::{DateTime, NaiveDate};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Kind {
    #[default]
    All,
    Photo,
    Video,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filters {
    pub kind: Kind,
    pub album: Option<String>,
    pub from: Option<NaiveDate>,
    pub through: Option<NaiveDate>,
    pub min: Option<u64>,
    pub max: Option<u64>,
    pub exclude_favorites: bool,
}

fn day(s: &str) -> Result<Option<NaiveDate>> {
    let s = s.trim();
    if s.is_empty() {
        return Ok(None);
    }
    NaiveDate::parse_from_str(s, "%Y-%m-%d")
        .ok()
        .filter(|d| d.to_string() == s)
        .map(Some)
        .ok_or("Use a valid date in YYYY-MM-DD format.")
}

fn size(s: &str) -> Result<Option<u64>> {
    if s.trim().is_empty() {
        return Ok(None);
    }
    s.trim()
        .parse::<u64>()
        .ok()
        .and_then(|n| n.checked_mul(1 << 20))
        .map(Some)
        .ok_or("Use whole, non-negative MiB values.")
}

impl Filters {
    pub fn parse(
        kind: Kind,
        album: Option<String>,
        dates: (&str, &str),
        sizes: (&str, &str),
        exclude_favorites: bool,
    ) -> Result<Self> {
        let (from, through) = (day(dates.0)?, day(dates.1)?);
        let (min, max) = (size(sizes.0)?, size(sizes.1)?);
        if from.zip(through).is_some_and(|(a, b)| a > b) {
            return Err("Start date must not follow end date.");
        }
        if min.zip(max).is_some_and(|(a, b)| a > b) {
            return Err("Minimum size must not exceed maximum size.");
        }
        Ok(Self {
            kind,
            album,
            from,
            through,
            min,
            max,
            exclude_favorites,
        })
    }

    // Album membership is resolved separately and cached for this session.
    pub fn matches(&self, a: &Asset) -> bool {
        if (self.kind == Kind::Video && !a.video())
            || (self.kind == Kind::Photo && a.video())
            || (self.exclude_favorites && a.is_favorite != Some(false))
        {
            return false;
        }
        if self.min.is_some() || self.max.is_some() {
            let Some(bytes) = a.bytes() else { return false };
            if self.min.is_some_and(|n| bytes < n) || self.max.is_some_and(|n| bytes > n) {
                return false;
            }
        }
        if self.from.is_some() || self.through.is_some() {
            let Some(date) = a
                .file_created_at
                .as_deref()
                .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                .map(|d| d.naive_utc().date())
            else {
                return false;
            };
            if self.from.is_some_and(|d| date < d) || self.through.is_some_and(|d| date > d) {
                return false;
            }
        }
        true
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ranges() {
        for (dates, sizes) in [
            (("2027-02-29", ""), ("", "")),
            (("2025-01-02", "2025-01-01"), ("", "")),
            (("", ""), ("2", "1")),
            (("", ""), ("-1", "")),
            (("", ""), ("18446744073709551615", "")),
        ] {
            assert!(Filters::parse(Kind::All, None, dates, sizes, false).is_err());
        }
    }
    #[test]
    fn combined_inclusive() {
        let mut a = Asset::sample(0, "example");
        a.file_created_at = Some("2026-01-02T00:01:00+02:00".into());
        let mut f = Filters::parse(
            Kind::Photo,
            None,
            ("2026-01-01", "2026-01-01"),
            ("1", "1"),
            true,
        )
        .unwrap();
        assert!(f.matches(&a));
        a.is_favorite = Some(true);
        assert!(!f.matches(&a));
        f.exclude_favorites = false;
        f.kind = Kind::Video;
        assert!(!f.matches(&a));
        f.kind = Kind::All;
        a.exif_info = None;
        assert!(!f.matches(&a));
        assert!(Filters::default().matches(&a));
    }
}
