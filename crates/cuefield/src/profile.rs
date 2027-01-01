use serde::{Deserialize, Serialize};
use serde_json::Value;

const BEAT_COMBOS: &[&str] = &["", "downbeat", "push", "drop", "rebound", "accent"];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BeatEvent {
    pub time: f64,
    pub index: usize,
    pub strength: f64,
    pub confidence: f64,
    pub impact: f64,
    pub low: f64,
    pub body: f64,
    pub snap: f64,
    pub combo: String,
    pub downbeat: bool,
    pub primary: bool,
    pub camera: bool,
    pub pulse: bool,
    pub step: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BeatGridQuality {
    pub step: f64,
    pub bpm: f64,
    pub tempo_stability: f64,
    pub beat_confidence: f64,
    pub downbeat_stability: f64,
    pub data_confidence: f64,
    pub trusted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NormalizedTrackProfile {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub duration: f64,
    pub grid_step: f64,
    pub beats: Vec<BeatEvent>,
    pub quality: BeatGridQuality,
}

fn as_f64(v: Option<&Value>, fallback: f64) -> f64 {
    v.and_then(|x| {
        x.as_f64()
            .or_else(|| x.as_str().and_then(|s| s.parse().ok()))
    })
    .filter(|n| n.is_finite())
    .unwrap_or(fallback)
}

fn clamp01(v: f64) -> f64 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn median(values: &[f64]) -> f64 {
    let mut list: Vec<f64> = values.iter().copied().filter(|v| v.is_finite()).collect();
    if list.is_empty() {
        return 0.0;
    }
    list.sort_by(|a, b| a.total_cmp(b));
    let mid = list.len() / 2;
    if list.len() % 2 == 1 {
        list[mid]
    } else {
        (list[mid - 1] + list[mid]) * 0.5
    }
}

fn normalize_beat(raw: &Value, index: usize, grid_step: f64) -> BeatEvent {
    if let Some(arr) = raw.as_array() {
        let flags = as_f64(arr.get(8), 0.0).round().max(0.0) as u32;
        let combo_idx = as_f64(arr.get(7), 0.0).round().max(0.0) as usize;
        let combo = BEAT_COMBOS
            .get(combo_idx)
            .copied()
            .unwrap_or("")
            .to_string();
        return BeatEvent {
            time: as_f64(arr.first(), 0.0),
            index,
            strength: as_f64(arr.get(1), 0.5),
            confidence: as_f64(arr.get(2), 0.5),
            impact: as_f64(arr.get(3), as_f64(arr.get(1), 0.25)),
            low: as_f64(arr.get(4), as_f64(arr.get(9), 0.0)),
            body: as_f64(arr.get(5), 0.0),
            snap: as_f64(arr.get(6), as_f64(arr.get(10), 0.0)),
            downbeat: combo == "downbeat",
            combo,
            primary: (flags & 1) != 0,
            camera: (flags & 2) != 0,
            pulse: (flags & 4) != 0,
            step: as_f64(arr.get(11), grid_step),
        };
    }
    if let Some(t) = raw.as_f64() {
        return BeatEvent {
            time: t,
            index,
            strength: 0.5,
            confidence: 0.5,
            impact: 0.25,
            low: 0.0,
            body: 0.0,
            snap: 0.0,
            combo: String::new(),
            downbeat: index.is_multiple_of(4),
            primary: true,
            camera: true,
            pulse: true,
            step: grid_step,
        };
    }
    let combo = raw
        .get("combo")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let downbeat = raw
        .get("downbeat")
        .and_then(Value::as_bool)
        .unwrap_or(false)
        || combo == "downbeat";
    BeatEvent {
        time: as_f64(raw.get("time"), 0.0),
        index,
        strength: as_f64(raw.get("strength"), 0.5),
        confidence: as_f64(raw.get("confidence"), 0.5),
        impact: as_f64(raw.get("impact"), 0.25),
        low: as_f64(raw.get("low"), 0.0),
        body: as_f64(raw.get("body"), 0.0),
        snap: as_f64(raw.get("snap"), 0.0),
        combo,
        downbeat,
        primary: raw.get("primary").and_then(Value::as_bool).unwrap_or(true),
        camera: raw.get("camera").and_then(Value::as_bool).unwrap_or(true),
        pulse: raw.get("pulse").and_then(Value::as_bool).unwrap_or(true),
        step: as_f64(raw.get("step"), grid_step),
    }
}

pub fn normalize_beat_map(
    id: &str,
    title: &str,
    artist: &str,
    map: &Value,
) -> NormalizedTrackProfile {
    let raw_grid_step = as_f64(map.get("gridStep"), 0.0);
    let duration = as_f64(map.get("duration"), 0.0);
    let raw_beats = ["cameraBeats", "beats", "kicks"]
        .iter()
        .filter_map(|key| map.get(*key)?.as_array())
        .find(|events| !events.is_empty())
        .map_or(&[][..], Vec::as_slice);

    let beats: Vec<BeatEvent> = raw_beats
        .iter()
        .filter(|event| {
            let time = match event {
                Value::Array(row) => as_f64(row.first(), -1.0),
                Value::Object(obj) => as_f64(obj.get("time"), -1.0),
                _ => event.as_f64().unwrap_or(-1.0),
            };
            time >= 0.0 && (duration <= 0.0 || time <= duration)
        })
        .enumerate()
        .map(|(i, v)| normalize_beat(v, i, raw_grid_step))
        .collect();

    let intervals: Vec<f64> = beats
        .windows(2)
        .map(|w| w[1].time - w[0].time)
        .filter(|&d| d > 0.18 && d < 1.8)
        .collect();
    let step = if raw_grid_step > 0.0 {
        raw_grid_step
    } else {
        median(&intervals)
    };
    let devs: Vec<f64> = intervals.iter().map(|d| (d - step).abs()).collect();
    let rel_mad = if step > 0.0 {
        median(&devs) / step
    } else {
        1.0
    };
    let tempo_stability = clamp01(1.0 - rel_mad / 0.12);
    let beat_confidence = if beats.is_empty() {
        0.0
    } else {
        clamp01(beats.iter().map(|b| clamp01(b.confidence)).sum::<f64>() / beats.len() as f64)
    };

    let downbeats: Vec<&BeatEvent> = beats.iter().filter(|b| b.downbeat).collect();
    let db_intervals: Vec<f64> = downbeats
        .windows(2)
        .map(|w| w[1].time - w[0].time)
        .filter(|&d| d > 0.0)
        .collect();
    let expected_bar = step * 4.0;
    let db_err = if expected_bar > 0.0 && !db_intervals.is_empty() {
        let errs: Vec<f64> = db_intervals
            .iter()
            .map(|d| (d - expected_bar).abs() / expected_bar)
            .collect();
        median(&errs)
    } else {
        1.0
    };
    let downbeat_stability = clamp01(1.0 - db_err / 0.18);
    let enough_beats = clamp01(beats.len() as f64 / 48.0);
    let range_valid = if (0.3..=1.0).contains(&step) {
        1.0
    } else {
        0.0
    };
    let partial_penalty = if map.get("partial").and_then(Value::as_bool).unwrap_or(false) {
        0.72
    } else {
        1.0
    };
    let data_confidence = clamp01(
        (tempo_stability * 0.36
            + beat_confidence * 0.22
            + downbeat_stability * 0.24
            + enough_beats * 0.18)
            * range_valid
            * partial_penalty,
    );

    let last_beat = beats.last().map(|b| b.time).unwrap_or(0.0);
    let duration = duration.max(last_beat);
    let bpm = if step > 0.0 {
        (60.0 / step * 10.0).round() / 10.0
    } else {
        0.0
    };

    NormalizedTrackProfile {
        id: id.to_string(),
        title: title.to_string(),
        artist: artist.to_string(),
        duration,
        grid_step: step,
        beats,
        quality: BeatGridQuality {
            step,
            bpm,
            tempo_stability,
            beat_confidence,
            downbeat_stability,
            data_confidence,
            trusted: data_confidence >= 0.45 && step > 0.0,
        },
    }
}
