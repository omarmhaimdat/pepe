//! Multi-stage load profiles (`--stages` / `[[stages]]` in `pepe.toml`):
//! ramp concurrency or arrival rate linearly across named phases, e.g.
//! `30s:50,2m:50,30s:200,30s:0` or `30s:100/s,2m:500/s,30s:100/s`.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::cli::Cli;

/// What a stage ramps toward
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum StageTarget {
    Concurrency(u32),
    Rate(f64),
}

/// One segment of a multi-stage load profile
#[derive(Debug, Clone, PartialEq)]
pub struct Stage {
    pub duration: Duration,
    pub target: StageTarget,
}

/// TOML representation of a stage in `pepe.toml`:
/// ```toml
/// [[stages]]
/// duration = "30s"
/// target = 100
/// ```
/// or with `rate = 500.0` instead of `target`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct StageConfig {
    pub duration: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rate: Option<f64>,
}

impl StageConfig {
    pub fn to_spec(&self) -> Result<String, String> {
        match (self.target, self.rate) {
            (Some(c), None) => Ok(format!("{}:{c}", self.duration)),
            (None, Some(r)) => Ok(format!("{}:{r}/s", self.duration)),
            (Some(_), Some(_)) => Err(
                "a [[stages]] entry may set either target (concurrency) or rate, not both".into(),
            ),
            (None, None) => Err("a [[stages]] entry needs target (concurrency) or rate".into()),
        }
    }

    pub fn from_stage(stage: &Stage) -> Self {
        let secs = stage.duration.as_secs();
        let duration = if secs > 0 && secs % 60 == 0 {
            format!("{}m", secs / 60)
        } else {
            format!("{secs}s")
        };
        match stage.target {
            StageTarget::Concurrency(c) => Self {
                duration,
                target: Some(c),
                rate: None,
            },
            StageTarget::Rate(r) => Self {
                duration,
                target: None,
                rate: Some(r),
            },
        }
    }
}

/// Parse one or more `--stages` arguments (comma-separated or repeated),
/// e.g. `30s:50,2m:50,30s:200,30s:0` or `30s:100/s,2m:500/s`.
pub fn parse_stages(specs: &[String]) -> Result<Vec<Stage>, String> {
    let mut stages = Vec::new();
    let mut is_rate: Option<bool> = None;

    for spec in specs {
        for raw in spec.split(',') {
            let item = raw.trim();
            if item.is_empty() {
                continue;
            }
            let (dur_str, target_str) = item.split_once(':').ok_or_else(|| {
                format!(
                    "{item:?}: expected DURATION:TARGET (e.g. 30s:100 for concurrency or 30s:500/s for rate)"
                )
            })?;
            let duration = Cli::parse_duration(dur_str.trim())
                .map(Duration::from_millis)
                .map_err(|_| format!("{item:?}: invalid stage duration {:?}", dur_str.trim()))?;
            if duration.is_zero() {
                return Err(format!("{item:?}: stage duration must be greater than 0"));
            }
            let target_str = target_str.trim();
            let (target, stage_is_rate) = if let Some(rate_str) = target_str.strip_suffix("/s") {
                let r: f64 = rate_str.trim().parse().map_err(|_| {
                    format!("{item:?}: invalid rate {rate_str:?} (expected e.g. 500/s)")
                })?;
                if !(r >= 0.0 && r.is_finite()) {
                    return Err(format!("{item:?}: stage rate must be >= 0"));
                }
                (StageTarget::Rate(r), true)
            } else {
                let c: u32 = target_str
                    .parse()
                    .map_err(|_| format!("{item:?}: invalid concurrency target {target_str:?}"))?;
                (StageTarget::Concurrency(c), false)
            };

            if let Some(expected_rate) = is_rate {
                if expected_rate != stage_is_rate {
                    return Err(
                        "all stages must use the same target kind: either all concurrency (30s:100) or all rate (30s:500/s)"
                            .to_string(),
                    );
                }
            } else {
                is_rate = Some(stage_is_rate);
            }

            stages.push(Stage { duration, target });
        }
    }

    if stages.is_empty() {
        return Err("at least one stage is required, e.g. --stages '30s:50,1m:50,30s:0'".into());
    }
    Ok(stages)
}

/// Sum of all stage durations
pub fn total_duration(stages: &[Stage]) -> Duration {
    stages.iter().map(|s| s.duration).sum()
}

/// True when the stages control arrival rate rather than concurrency
pub fn is_rate_profile(stages: &[Stage]) -> bool {
    matches!(stages.first().map(|s| s.target), Some(StageTarget::Rate(_)))
}

/// Peak concurrency across all stages (None for rate profiles)
pub fn peak_concurrency(stages: &[Stage]) -> Option<u32> {
    stages
        .iter()
        .filter_map(|s| match s.target {
            StageTarget::Concurrency(c) => Some(c),
            StageTarget::Rate(_) => None,
        })
        .max()
}

/// Peak rate across all stages (None for concurrency profiles)
pub fn peak_rate(stages: &[Stage]) -> Option<f64> {
    stages
        .iter()
        .filter_map(|s| match s.target {
            StageTarget::Rate(r) => Some(r),
            StageTarget::Concurrency(_) => None,
        })
        .reduce(f64::max)
}

/// Linearly interpolated target value at `elapsed` along the stage profile
pub fn target_at(stages: &[Stage], initial: f64, elapsed: Duration) -> f64 {
    let mut cursor = Duration::ZERO;
    let mut prev = initial;
    for stage in stages {
        let end_val = match stage.target {
            StageTarget::Concurrency(c) => c as f64,
            StageTarget::Rate(r) => r,
        };
        let next = cursor + stage.duration;
        if elapsed < next {
            let frac = if stage.duration.is_zero() {
                1.0
            } else {
                (elapsed.saturating_sub(cursor).as_secs_f64() / stage.duration.as_secs_f64())
                    .clamp(0.0, 1.0)
            };
            return prev + (end_val - prev) * frac;
        }
        cursor = next;
        prev = end_val;
    }
    prev
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_concurrency_and_rate_stages() {
        let stages = parse_stages(&["30s:50,1m:50,30s:200,30s:0".into()]).unwrap();
        assert_eq!(stages.len(), 4);
        assert_eq!(total_duration(&stages), Duration::from_secs(150));
        assert_eq!(peak_concurrency(&stages), Some(200));
        assert!(!is_rate_profile(&stages));

        let rate_stages = parse_stages(&["10s:100/s,20s:500/s".into()]).unwrap();
        assert_eq!(rate_stages.len(), 2);
        assert_eq!(peak_rate(&rate_stages), Some(500.0));
        assert!(is_rate_profile(&rate_stages));
    }

    #[test]
    fn rejects_mixed_and_invalid_stages() {
        assert!(parse_stages(&["10s:50,10s:100/s".into()]).is_err());
        assert!(parse_stages(&["0s:50".into()]).is_err());
        assert!(parse_stages(&["10s".into()]).is_err());
        assert!(parse_stages(&["".into()]).is_err());
    }

    #[test]
    fn interpolates_linearly_across_stages() {
        let stages = parse_stages(&["10s:100,10s:100,10s:0".into()]).unwrap();
        assert!((target_at(&stages, 0.0, Duration::from_secs(0)) - 0.0).abs() < 1e-6);
        assert!((target_at(&stages, 0.0, Duration::from_secs(5)) - 50.0).abs() < 1e-6);
        assert!((target_at(&stages, 0.0, Duration::from_secs(10)) - 100.0).abs() < 1e-6);
        assert!((target_at(&stages, 0.0, Duration::from_secs(15)) - 100.0).abs() < 1e-6);
        assert!((target_at(&stages, 0.0, Duration::from_secs(25)) - 50.0).abs() < 1e-6);
        assert!((target_at(&stages, 0.0, Duration::from_secs(30)) - 0.0).abs() < 1e-6);
    }
}
