use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SummaryStats {
    pub count: usize,
    pub p50: Option<f64>,
    pub p95: Option<f64>,
    pub max: Option<f64>,
    pub min: Option<f64>,
}

impl SummaryStats {
    #[must_use]
    pub fn empty() -> Self {
        Self {
            count: 0,
            p50: None,
            p95: None,
            max: None,
            min: None,
        }
    }
}

/// Nearest-rank percentile: the ascending `ceil(quantile * n)`-th value.
#[must_use]
pub fn percentile_nearest_rank(values: &[f64], quantile: f64) -> Option<f64> {
    if values.is_empty() || !quantile.is_finite() || !(0.0 < quantile && quantile <= 1.0) {
        return None;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let rank = (quantile * sorted.len() as f64).ceil() as usize;
    let index = rank.saturating_sub(1).min(sorted.len() - 1);
    Some(sorted[index])
}

#[must_use]
pub fn summarize(values: &[f64]) -> SummaryStats {
    if values.is_empty() {
        return SummaryStats::empty();
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    SummaryStats {
        count: sorted.len(),
        p50: percentile_nearest_rank(&sorted, 0.50),
        p95: percentile_nearest_rank(&sorted, 0.95),
        max: sorted.last().copied(),
        min: sorted.first().copied(),
    }
}

#[cfg(test)]
mod tests {
    use super::{percentile_nearest_rank, summarize};

    #[test]
    fn empty_summary_uses_nulls() {
        let stats = summarize(&[]);
        assert_eq!(stats.count, 0);
        assert_eq!(stats.p50, None);
        assert_eq!(stats.p95, None);
        assert_eq!(stats.max, None);
        assert_eq!(stats.min, None);
    }

    #[test]
    fn nearest_rank_p95_uses_ceiling_rule_for_small_samples() {
        let one = [9.0];
        assert_eq!(percentile_nearest_rank(&one, 0.95), Some(9.0));

        let nineteen = (1..=19).map(f64::from).collect::<Vec<_>>();
        assert_eq!(percentile_nearest_rank(&nineteen, 0.95), Some(19.0));
        assert_eq!(percentile_nearest_rank(&nineteen, 0.50), Some(10.0));
    }

    #[test]
    fn nearest_rank_p95_uses_nineteenth_of_twenty_and_twentieth_of_twenty_one() {
        let twenty = (1..=20).map(f64::from).collect::<Vec<_>>();
        assert_eq!(percentile_nearest_rank(&twenty, 0.95), Some(19.0));

        let twenty_one = (1..=21).map(f64::from).collect::<Vec<_>>();
        assert_eq!(percentile_nearest_rank(&twenty_one, 0.95), Some(20.0));
    }

    #[test]
    fn summarize_sorts_before_computing_all_fields() {
        let stats = summarize(&[40.0, 10.0, 30.0, 20.0]);
        assert_eq!(stats.count, 4);
        assert_eq!(stats.min, Some(10.0));
        assert_eq!(stats.p50, Some(20.0));
        assert_eq!(stats.p95, Some(40.0));
        assert_eq!(stats.max, Some(40.0));
    }
}
