use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum FeedbackError {
    #[error("RATING_MUST_BE_1_2_OR_3")]
    InvalidRating,
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StatBucket {
    pub key: String,
    pub total: usize,
    pub passed: usize,
    pub failed: usize,
    pub pending: usize,
    pub pass_rate: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FeedbackStats {
    pub total: usize,
    pub all_versions: bool,
    pub rating_counts: HashMap<String, usize>,
    pub pass_rate: f64,
    pub by_cohort: Vec<StatBucket>,
    pub by_recipe: Vec<StatBucket>,
    pub by_tier: Vec<StatBucket>,
    pub by_overlap_class: Vec<StatBucket>,
    pub by_risk: Vec<StatBucket>,
    pub by_pair: Vec<StatBucket>,
    pub failed_samples: Vec<Value>,
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn compact_str(v: Option<&Value>, max_len: usize) -> String {
    let raw = match v {
        Some(Value::String(s)) => s.as_str(),
        _ => "",
    };
    raw.trim().chars().take(max_len).collect()
}

pub fn append_feedback(file_path: &Path, input: &Value) -> Result<Value, FeedbackError> {
    let rating = input
        .get("rating")
        .and_then(Value::as_u64)
        .filter(|&r| matches!(r, 1..=3))
        .ok_or(FeedbackError::InvalidRating)?;

    let version = input.get("version").cloned().unwrap_or_else(|| {
        json!({
            "buildSha": "dev",
            "plannerVersion": "cuefield-rust-v3",
            "runtimeVersion": "mineradio-rust-v3",
            "auditionCohort": "live",
            "variantId": "current"
        })
    });

    let record = json!({
        "schema": "cuefield-feedback-v2",
        "version": version,
        "createdAt": chrono::Utc::now().to_rfc3339(),
        "rating": rating,
        "note": compact_str(input.get("note"), 240),
        "pair": input.get("pair").cloned().unwrap_or_else(|| json!({})),
        "transition": input.get("transition").cloned().unwrap_or_else(|| json!({})),
    });

    if let Some(parent) = file_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(file_path)?;
    writeln!(
        file,
        "{}",
        serde_json::to_string(&record).unwrap_or_default()
    )?;
    Ok(record)
}

fn add_bucket(map: &mut HashMap<String, StatBucket>, raw_key: &str, rating: u64) {
    let key = if raw_key.trim().is_empty() {
        "unknown".to_string()
    } else {
        raw_key.trim().chars().take(120).collect()
    };
    let entry = map.entry(key.clone()).or_insert_with(|| StatBucket {
        key,
        total: 0,
        passed: 0,
        failed: 0,
        pending: 0,
        pass_rate: 0.0,
    });
    entry.total += 1;
    match rating {
        1 => entry.passed += 1,
        2 => entry.failed += 1,
        3 => entry.pending += 1,
        _ => {}
    }
}

fn finalize_buckets(map: HashMap<String, StatBucket>) -> Vec<StatBucket> {
    let mut out: Vec<StatBucket> = map
        .into_values()
        .map(|mut b| {
            b.pass_rate = if b.total > 0 {
                round3(b.passed as f64 / b.total as f64)
            } else {
                0.0
            };
            b
        })
        .collect();
    out.sort_by(|a, b| {
        b.total
            .cmp(&a.total)
            .then_with(|| b.failed.cmp(&a.failed))
            .then_with(|| a.key.cmp(&b.key))
    });
    out
}

pub fn read_feedback_stats(file_path: &Path) -> FeedbackStats {
    let mut by_cohort = HashMap::new();
    let mut by_recipe = HashMap::new();
    let mut by_tier = HashMap::new();
    let mut by_overlap = HashMap::new();
    let mut by_risk = HashMap::new();
    let mut by_pair = HashMap::new();
    let mut r1 = 0usize;
    let mut r2 = 0usize;
    let mut r3 = 0usize;
    let mut failed_samples = Vec::new();

    if let Ok(raw) = fs::read_to_string(file_path) {
        for line in raw.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let Ok(rec) = serde_json::from_str::<Value>(line) else {
                continue;
            };
            let Some(rating) = rec
                .get("rating")
                .and_then(Value::as_u64)
                .filter(|&r| matches!(r, 1..=3))
            else {
                continue;
            };
            match rating {
                1 => r1 += 1,
                2 => r2 += 1,
                3 => r3 += 1,
                _ => {}
            }
            let cohort = match (
                rec.pointer("/version/auditionCohort")
                    .and_then(Value::as_str),
                rec.pointer("/version/buildSha").and_then(Value::as_str),
            ) {
                (Some(c), Some(s)) if !c.trim().is_empty() && !s.trim().is_empty() => {
                    format!("{}@{}", c.trim(), s.trim())
                }
                _ => "legacy-unversioned".into(),
            };
            let tr = rec.get("transition").unwrap_or(&Value::Null);
            let recipe = tr
                .get("transitionRecipe")
                .or_else(|| tr.get("recipe"))
                .or_else(|| tr.get("executionMode"))
                .and_then(Value::as_str)
                .unwrap_or("unknown");
            let tier = tr.get("tier").and_then(Value::as_str).unwrap_or("unknown");
            let overlap = tr
                .get("overlapClass")
                .and_then(Value::as_str)
                .unwrap_or("unknown");
            let pair = rec.get("pair").unwrap_or(&Value::Null);
            let pair_key = format!(
                "{} -> {}",
                pair.get("fromTitle")
                    .or_else(|| pair.get("fromKey"))
                    .and_then(Value::as_str)
                    .unwrap_or("A"),
                pair.get("toTitle")
                    .or_else(|| pair.get("toKey"))
                    .and_then(Value::as_str)
                    .unwrap_or("B"),
            );
            add_bucket(&mut by_cohort, &cohort, rating);
            add_bucket(&mut by_recipe, recipe, rating);
            add_bucket(&mut by_tier, tier, rating);
            add_bucket(&mut by_overlap, overlap, rating);
            add_bucket(&mut by_pair, &pair_key, rating);

            let risks: Vec<&str> = tr
                .get("risks")
                .and_then(Value::as_array)
                .map(|arr| arr.iter().filter_map(Value::as_str).collect())
                .unwrap_or_default();
            if risks.is_empty() {
                add_bucket(&mut by_risk, "none", rating);
            } else {
                for r in risks {
                    add_bucket(&mut by_risk, r, rating);
                }
            }
            if rating != 1 {
                failed_samples.push(rec);
            }
        }
    }

    let total = r1 + r2 + r3;
    let mut rating_counts = HashMap::new();
    rating_counts.insert("1".into(), r1);
    rating_counts.insert("2".into(), r2);
    rating_counts.insert("3".into(), r3);

    FeedbackStats {
        total,
        all_versions: true,
        rating_counts,
        pass_rate: if total > 0 {
            round3(r1 as f64 / total as f64)
        } else {
            0.0
        },
        by_cohort: finalize_buckets(by_cohort),
        by_recipe: finalize_buckets(by_recipe),
        by_tier: finalize_buckets(by_tier),
        by_overlap_class: finalize_buckets(by_overlap),
        by_risk: finalize_buckets(by_risk),
        by_pair: finalize_buckets(by_pair).into_iter().take(20).collect(),
        failed_samples: failed_samples.into_iter().take(20).collect(),
    }
}
