use chrono::{DateTime, Duration, Utc};

use crate::error::AppError;

pub fn calculate_end_at(
    start_at: DateTime<Utc>,
    duration_minutes: i32,
) -> Result<DateTime<Utc>, AppError> {
    if duration_minutes <= 0 {
        return Err(AppError::internal("service type duration must be positive"));
    }

    Ok(start_at + Duration::minutes(i64::from(duration_minutes)))
}

pub fn overlaps(
    requested_start: DateTime<Utc>,
    requested_end: DateTime<Utc>,
    existing_start: DateTime<Utc>,
    existing_end: DateTime<Utc>,
) -> bool {
    requested_start < existing_end && requested_end > existing_start
}

pub fn choose_lowest(candidates: &[String]) -> Option<&str> {
    candidates.first().map(String::as_str)
}

#[cfg(test)]
mod tests {
    use chrono::{TimeZone, Utc};

    use super::{calculate_end_at, choose_lowest, overlaps};

    #[test]
    fn overlap_detects_intersection() {
        let requested_start = Utc.with_ymd_and_hms(2099, 1, 15, 9, 0, 0).unwrap();
        let requested_end = Utc.with_ymd_and_hms(2099, 1, 15, 11, 0, 0).unwrap();
        let existing_start = Utc.with_ymd_and_hms(2099, 1, 15, 10, 0, 0).unwrap();
        let existing_end = Utc.with_ymd_and_hms(2099, 1, 15, 12, 0, 0).unwrap();

        assert!(overlaps(
            requested_start,
            requested_end,
            existing_start,
            existing_end
        ));
    }

    #[test]
    fn overlap_respects_touching_boundaries() {
        let requested_start = Utc.with_ymd_and_hms(2099, 1, 15, 9, 0, 0).unwrap();
        let requested_end = Utc.with_ymd_and_hms(2099, 1, 15, 11, 0, 0).unwrap();
        let existing_start = Utc.with_ymd_and_hms(2099, 1, 15, 11, 0, 0).unwrap();
        let existing_end = Utc.with_ymd_and_hms(2099, 1, 15, 12, 0, 0).unwrap();

        assert!(!overlaps(
            requested_start,
            requested_end,
            existing_start,
            existing_end
        ));
    }

    #[test]
    fn duration_calculation_uses_minutes() {
        let start_at = Utc.with_ymd_and_hms(2099, 1, 15, 9, 0, 0).unwrap();
        let end_at = calculate_end_at(start_at, 120).expect("duration should be valid");

        assert_eq!(end_at, Utc.with_ymd_and_hms(2099, 1, 15, 11, 0, 0).unwrap());
    }

    #[test]
    fn deterministic_selection_uses_lowest_candidate() {
        let candidates = vec!["tech_001".to_string(), "tech_003".to_string()];

        assert_eq!(choose_lowest(&candidates), Some("tech_001"));
    }
}
