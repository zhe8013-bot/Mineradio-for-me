use crate::lrc::{find_section_entries, parse_lrc};
use crate::profile::{NormalizedTrackProfile, normalize_beat_map};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransitionRequest {
    #[serde(default)]
    pub from_key: String,
    #[serde(default)]
    pub to_key: String,
    #[serde(default)]
    pub from_title: String,
    #[serde(default)]
    pub from_artist: String,
    #[serde(default)]
    pub to_title: String,
    #[serde(default)]
    pub to_artist: String,
    #[serde(default)]
    pub from_lrc: String,
    #[serde(default)]
    pub to_lrc: String,
    #[serde(default)]
    pub from_map: Value,
    #[serde(default)]
    pub to_map: Value,
    #[serde(default)]
    pub set_mode: String,
    pub minimum_listen_until: Option<f64>,
    pub max_entry_time: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimelinePoint {
    pub at: f64,
    pub action: String,
    pub gain_from: f64,
    pub gain_to: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransitionPlan {
    pub ok: bool,
    pub planner_version: String,
    pub recipe: String,
    pub transition_recipe: String,
    pub execution_mode: String,
    pub tier: String,
    pub score: f64,
    pub exit_time: f64,
    pub entry_time: f64,
    pub mix_start: f64,
    pub handoff_at: f64,
    pub landing_at: f64,
    pub overlap_duration: f64,
    pub overlap_class: String,
    pub bpm_a: f64,
    pub bpm_b: f64,
    pub relative_tempo_delta: f64,
    pub beat_grid_trusted: bool,
    pub minimum_listen_until: f64,
    pub route: String,
    pub compatibility_class: String,
    pub timeline: Vec<TimelinePoint>,
    pub risks: Vec<String>,
}

impl TransitionPlan {
    /// Keep absolute planner points for diagnostics. The player consumes relative
    /// seconds for actions, milliseconds for ramps, and takes ownership at full gain.
    pub fn playback_response(&self) -> Value {
        if !self.ok {
            return json!({"ok": false, "error": "CUEFIELD_NO_SAFE_WINDOW"});
        }
        let span = round3(self.landing_at - self.mix_start);
        let duration_ms = (span * 1000.0).round() as u64;
        let mut response = json!(self);
        response["chosen"] = json!({
            "recipe": self.recipe,
            "transitionRecipe": self.transition_recipe,
            "score": self.score,
            "evaluation": {"tier": self.tier, "score": self.score, "risks": self.risks},
            "protectedUntil": self.minimum_listen_until,
            "exit": {"time": self.exit_time},
            "entry": {"time": self.entry_time},
            "mixStart": self.mix_start,
            "handoffAt": self.landing_at,
            "audibleOverlap": span,
            "overlapClass": self.overlap_class,
            "timeline": [
                {"t": 0, "deck": "B", "op": "play", "at": self.entry_time, "volume": 0},
                {"t": 0, "deck": "B", "op": "volume", "value": 1,
                 "curve": "equal-power-in", "duration": duration_ms},
                {"t": 0, "deck": "A", "op": "volume", "value": 0,
                 "curve": "equal-power-out", "duration": duration_ms},
                {"t": span, "deck": "B", "op": "handoff"}
            ]
        });
        response
    }
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn snap_to_downbeat(profile: &NormalizedTrackProfile, target: f64, min_t: f64, max_t: f64) -> f64 {
    let clamped = target.clamp(min_t, max_t);
    // Sparse maps must not skip a long outro or intro to find a distant downbeat.
    let max_shift = 4.0 * profile.grid_step.clamp(0.3, 1.0);
    profile
        .beats
        .iter()
        .filter(|b| b.time >= min_t && b.time <= max_t && b.downbeat)
        .min_by(|a, b| {
            (a.time - clamped)
                .abs()
                .total_cmp(&(b.time - clamped).abs())
        })
        .map(|b| b.time)
        .filter(|t| (t - clamped).abs() <= max_shift)
        .unwrap_or(clamped)
}

pub fn plan_transition(req: &TransitionRequest) -> TransitionPlan {
    // A partial analysis may describe only the opening seconds of a full track.
    // Never infer the end of the track from the last detected beat.
    for map in [&req.from_map, &req.to_map] {
        if map["partial"] == true || !map["duration"].as_f64().is_some_and(|d| d > 0.0) {
            return TransitionPlan::default();
        }
    }
    let from = normalize_beat_map(
        &req.from_key,
        &req.from_title,
        &req.from_artist,
        &req.from_map,
    );
    let to = normalize_beat_map(&req.to_key, &req.to_title, &req.to_artist, &req.to_map);

    if from.beats.len() < 2 || to.beats.len() < 2 {
        return TransitionPlan::default();
    }
    let from_dur = from.duration;
    let to_dur = to.duration;

    let from_lrc = parse_lrc(&req.from_lrc);
    let to_lrc = parse_lrc(&req.to_lrc);
    let from_hooks = find_section_entries(&from_lrc, (from_dur * 0.18).min(30.0));
    let to_hooks = find_section_entries(&to_lrc, 8.0);

    let listening_floor = (from_dur * 0.58)
        .max(from_hooks.first().map(|h| h.time + 16.0).unwrap_or(45.0))
        .min((from_dur - 12.0).max(12.0))
        .max(req.minimum_listen_until.unwrap_or_default());

    let bpm_a = from.quality.bpm;
    let bpm_b = to.quality.bpm;
    let both_trusted = from.quality.trusted && to.quality.trusted;
    let rel_delta = if bpm_a > 0.0 && bpm_b > 0.0 {
        let direct = (bpm_a - bpm_b).abs() / bpm_a.max(bpm_b);
        let half = (bpm_a - bpm_b * 2.0).abs() / bpm_a.max(bpm_b * 2.0);
        let dbl = (bpm_a * 2.0 - bpm_b).abs() / (bpm_a * 2.0).max(bpm_b);
        direct.min(half).min(dbl)
    } else {
        1.0
    };

    let (recipe, compatibility_class, overlap_bars) = if both_trusted && rel_delta <= 0.06 {
        ("beat-matched-blend", "tight-tempo", 8.0)
    } else if both_trusted && rel_delta <= 0.12 {
        ("phrase-handoff", "compatible-tempo", 4.0)
    } else if !to_lrc.is_empty() {
        ("vocal-tail-crossfade", "lyric-guided", 3.0)
    } else {
        ("clean-outro-handoff", "safe-fallback", 2.0)
    };

    let step = if from.grid_step > 0.0 {
        from.grid_step
    } else {
        0.5
    };
    let overlap_duration = (overlap_bars * step).clamp(1.6, 12.0);

    // Reserve the entire crossfade on both sides of the musical exit point.
    let earliest_exit = listening_floor + overlap_duration * 0.4;
    let latest_exit = from_dur - (overlap_duration * 0.6).max(2.0);
    if earliest_exit > latest_exit || to_dur <= overlap_duration {
        return TransitionPlan::default();
    }
    let raw_exit = from_dur - overlap_duration - 4.0;
    let exit_time = snap_to_downbeat(&from, raw_exit, earliest_exit, latest_exit);

    let raw_entry = to_hooks
        .first()
        .filter(|h| h.time <= to_dur * 0.28)
        .map(|h| (h.time - overlap_duration * 0.5).max(0.0))
        .unwrap_or(0.0);
    let entry_limit = (to_dur * 0.30).min(req.max_entry_time.unwrap_or(32.0).clamp(0.0, 32.0));
    let entry_time = snap_to_downbeat(&to, raw_entry, 0.0, entry_limit);
    if entry_time + overlap_duration >= to_dur {
        return TransitionPlan::default();
    }

    let mix_start = (exit_time - overlap_duration * 0.4).max(0.0);
    let handoff_at = exit_time;
    let landing_at = (exit_time + overlap_duration * 0.6).min(from_dur);

    let tempo_score = (1.0 - rel_delta * 3.5).clamp(0.0, 1.0);
    let conf_score = (from.quality.data_confidence + to.quality.data_confidence) * 0.5;
    let score = round3((tempo_score * 0.55 + conf_score * 0.45).clamp(0.1, 0.99));
    let tier = if score >= 0.78 && both_trusted {
        "magic"
    } else if score >= 0.52 {
        "usable"
    } else {
        "usable_but_not_magic"
    };

    let overlap_class = if overlap_duration >= 6.0 {
        "long-blend"
    } else if overlap_duration >= 3.0 {
        "medium-phrase"
    } else {
        "short-tail"
    };

    let mut risks = Vec::new();
    if !both_trusted {
        risks.push("untrusted-beat-grid".into());
    }
    if rel_delta > 0.12 {
        risks.push("tempo-gap".into());
    }

    let timeline = vec![
        TimelinePoint {
            at: round3(mix_start),
            action: "cue-in".into(),
            gain_from: 1.0,
            gain_to: 0.0,
        },
        TimelinePoint {
            at: round3(handoff_at),
            action: "handoff".into(),
            gain_from: 0.5,
            gain_to: 0.85,
        },
        TimelinePoint {
            at: round3(landing_at),
            action: "land".into(),
            gain_from: 0.0,
            gain_to: 1.0,
        },
    ];

    TransitionPlan {
        ok: true,
        planner_version: "cuefield-rust-v3".into(),
        recipe: recipe.into(),
        transition_recipe: recipe.into(),
        execution_mode: if both_trusted {
            "beat-aligned".into()
        } else {
            "safe-crossfade".into()
        },
        tier: tier.into(),
        score,
        exit_time: round3(exit_time),
        entry_time: round3(entry_time),
        mix_start: round3(mix_start),
        handoff_at: round3(handoff_at),
        landing_at: round3(landing_at),
        overlap_duration: round3(overlap_duration),
        overlap_class: overlap_class.into(),
        bpm_a: round3(bpm_a),
        bpm_b: round3(bpm_b),
        relative_tempo_delta: round3(rel_delta),
        beat_grid_trusted: both_trusted,
        minimum_listen_until: round3(listening_floor),
        route: compatibility_class.into(),
        compatibility_class: compatibility_class.into(),
        timeline,
        risks,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn synthetic_map(bpm: f64, duration: f64) -> Value {
        let step = 60.0 / bpm;
        let mut beats = Vec::new();
        let mut t = 0.2;
        let mut i = 0;
        while t < duration {
            beats.push(json!({
                "time": t,
                "strength": 0.8,
                "confidence": 0.9,
                "impact": 0.7,
                "downbeat": i % 4 == 0,
                "combo": if i % 4 == 0 { "downbeat" } else { "push" },
                "step": step
            }));
            t += step;
            i += 1;
        }
        json!({ "duration": duration, "gridStep": step, "beats": beats })
    }

    #[test]
    fn plans_magic_beat_matched_blend_for_matching_bpm() {
        let req = TransitionRequest {
            from_key: "a".into(),
            to_key: "b".into(),
            from_title: "Track A".into(),
            from_artist: "Artist A".into(),
            to_title: "Track B".into(),
            to_artist: "Artist B".into(),
            from_lrc: "[00:35.00]Chorus line one\n[01:20.00]Chorus line one\n".into(),
            to_lrc: "[00:14.00]Hook B\n[00:58.00]Hook B\n".into(),
            from_map: synthetic_map(124.0, 180.0),
            to_map: synthetic_map(126.0, 190.0),
            set_mode: "smart".into(),
            minimum_listen_until: None,
            max_entry_time: None,
        };
        let plan = plan_transition(&req);
        assert!(plan.ok);
        assert_eq!(plan.recipe, "beat-matched-blend");
        assert_eq!(plan.tier, "magic");
        assert!(plan.beat_grid_trusted);
        assert!(plan.exit_time >= plan.minimum_listen_until);
        assert_eq!(plan.timeline.len(), 3);
        let response = plan.playback_response();
        let chosen = &response["chosen"];
        assert_eq!(chosen["evaluation"]["tier"], plan.tier);
        assert_eq!(chosen["evaluation"]["score"], plan.score);
        assert_eq!(chosen["mixStart"], plan.mix_start);
        assert_eq!(chosen["handoffAt"], plan.landing_at);
        assert_eq!(chosen["entry"]["time"], plan.entry_time);
        assert_eq!(chosen["exit"]["time"], plan.exit_time);
        let actions = chosen["timeline"].as_array().unwrap();
        let span = round3(plan.landing_at - plan.mix_start);
        assert_eq!(actions[0]["at"], plan.entry_time);
        assert_eq!(actions[1]["duration"], (span * 1000.0).round() as u64);
        assert_eq!(actions[1]["curve"], "equal-power-in");
        assert_eq!(actions[2]["duration"], actions[1]["duration"]);
        assert_eq!(actions[2]["curve"], "equal-power-out");
        assert_eq!(actions[3]["t"], span);
    }

    #[test]
    fn respects_listening_floor_and_entry_limit_even_after_snapping() {
        let req = serde_json::from_value(json!({
            "fromKey": "a", "toKey": "b",
            "fromMap": synthetic_map(120.0, 180.0),
            "toMap": synthetic_map(120.0, 240.0),
            "toLrc": "[00:50.00]intro",
            "minimumListenUntil": 174.0, "maxEntryTime": 9.0
        }))
        .unwrap();
        let plan = plan_transition(&req);
        assert!(plan.ok);
        assert!(plan.mix_start >= 174.0 && plan.landing_at <= 180.0);
        assert!(plan.entry_time > 0.0 && plan.entry_time <= 9.0);
    }

    #[test]
    fn does_not_schedule_from_incomplete_data_or_an_impossible_window() {
        let map = synthetic_map(120.0, 120.0);
        let mut req: TransitionRequest = serde_json::from_value(json!({
            "fromKey": "a", "toKey": "b", "fromMap": map, "toMap": map
        }))
        .unwrap();
        for bad in [
            Value::Null,
            json!({"beats": [0, 0.5]}),
            json!({"duration": 120, "beats": []}),
            json!({"duration": 120, "beats": [null, {}, [], -1, 300]}),
            json!({"duration": 120, "beats": [0, 0.5], "partial": true}),
            synthetic_map(120.0, 3.0),
        ] {
            req.from_map = bad;
            let response = plan_transition(&req).playback_response();
            assert_eq!(response["ok"], false);
            assert!(response.get("chosen").is_none());
        }
        req.from_map = map;
        req.minimum_listen_until = Some(119.5);
        assert!(!plan_transition(&req).ok);
    }

    #[test]
    fn sparse_beats_do_not_pull_the_transition_away_from_the_ends() {
        let req = serde_json::from_value(json!({
            "fromKey": "a", "toKey": "b",
            "fromMap": {"duration": 180, "cameraBeats": [], "beats": [110, 110.5]},
            "toMap": {"duration": 180, "kicks": [28, 28.5]}
        }))
        .unwrap();
        let plan = plan_transition(&req);
        assert!(plan.ok);
        assert!(plan.mix_start > 165.0);
        assert_eq!(plan.entry_time, 0.0);
    }
}
