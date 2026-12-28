use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::Cursor;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::DecoderOptions;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BeatItem {
    pub time: f64,
    pub strength: f64,
    pub confidence: f64,
    pub impact: f64,
    pub primary: bool,
    pub camera: bool,
    pub pulse: bool,
    pub tone: String,
    pub low: f64,
    pub body: f64,
    pub snap: f64,
    pub mass: f64,
    pub sharpness: f64,
    pub combo: String,
    pub step: f64,
    pub index: usize,
    pub dj: bool,
    pub grid: bool,
    pub kick_only: bool,
    pub server: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BeatMap {
    pub kicks: Vec<f64>,
    pub beats: Vec<BeatItem>,
    pub pulse_beats: Vec<BeatItem>,
    pub camera_beats: Vec<BeatItem>,
    pub duration: f64,
    pub visual_beat_count: usize,
    pub tempo_source: String,
    pub grid_step: f64,
    pub bpm: f64,
    pub analyzed_at: i64,
}

struct Biquad {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    x1: f64,
    x2: f64,
    y1: f64,
    y2: f64,
}

impl Biquad {
    fn new(highpass: bool, freq: f64, q: f64, sr: f64) -> Self {
        let f = freq.clamp(8.0, sr * 0.45);
        let w0 = 2.0 * std::f64::consts::PI * f / sr;
        let cos = w0.cos();
        let sin = w0.sin();
        let alpha = sin / (2.0 * if q > 0.0 { q } else { 0.707 });
        let (b0, b1, b2) = if highpass {
            ((1.0 + cos) * 0.5, -(1.0 + cos), (1.0 + cos) * 0.5)
        } else {
            ((1.0 - cos) * 0.5, 1.0 - cos, (1.0 - cos) * 0.5)
        };
        let inv = 1.0 / (1.0 + alpha);
        Self {
            b0: b0 * inv,
            b1: b1 * inv,
            b2: b2 * inv,
            a1: (-2.0 * cos) * inv,
            a2: (1.0 - alpha) * inv,
            x1: 0.0,
            x2: 0.0,
            y1: 0.0,
            y2: 0.0,
        }
    }

    #[inline]
    fn process(&mut self, x: f64) -> f64 {
        let y = self.b0 * x + self.b1 * self.x1 + self.b2 * self.x2
            - self.a1 * self.y1
            - self.a2 * self.y2;
        self.x2 = self.x1;
        self.x1 = x;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }
}

#[derive(Clone, Copy)]
struct Candidate {
    frame: usize,
    time: f64,
    low_tone: f64,
    hit_tone: f64,
    power: f64,
}

fn clamp01(v: f64) -> f64 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn percentile(arr: &[f64], p: f64) -> f64 {
    if arr.is_empty() {
        return 0.001;
    }
    let max_samples = 16000usize;
    let mut sample: Vec<f64> = if arr.len() <= max_samples {
        arr.to_vec()
    } else {
        let step = (arr.len() - 1) as f64 / (max_samples - 1) as f64;
        (0..max_samples)
            .map(|i| arr[((i as f64 * step).floor() as usize).min(arr.len() - 1)])
            .collect()
    };
    sample.sort_by(|a, b| a.total_cmp(b));
    let idx = ((sample.len() as f64 * p).floor() as usize).min(sample.len() - 1);
    let v = sample[idx];
    if v == 0.0 { 0.001 } else { v }
}

fn estimate_step(list: &[Candidate]) -> f64 {
    if list.len() < 3 {
        return 0.0;
    }
    let bin = 0.006;
    let mut hist: HashMap<i32, f64> = HashMap::new();
    let mut med_gaps = Vec::new();
    for ai in 0..list.len() {
        for bi in (ai + 1)..list.len().min(ai + 10) {
            let raw_gap = list[bi].time - list[ai].time;
            if raw_gap < 0.24 {
                continue;
            }
            if raw_gap > 2.55 {
                break;
            }
            for div in 1..=6 {
                let g = raw_gap / div as f64;
                if g < 0.31 {
                    break;
                }
                if g > 0.86 {
                    continue;
                }
                let weight = (list[ai].power * list[bi].power).max(0.001).sqrt()
                    / (((bi - ai) * div) as f64).sqrt();
                let key = (g / bin).round() as i32;
                *hist.entry(key).or_insert(0.0) += weight;
                med_gaps.push(g);
            }
        }
    }
    let mut best_key: Option<i32> = None;
    let mut best_score = 0.0;
    for (&k, &v) in &hist {
        let score = v
            + hist.get(&(k - 1)).copied().unwrap_or(0.0) * 0.72
            + hist.get(&(k + 1)).copied().unwrap_or(0.0) * 0.72;
        if score > best_score {
            best_score = score;
            best_key = Some(k);
        }
    }
    if let Some(k) = best_key {
        return k as f64 * bin;
    }
    if med_gaps.is_empty() {
        return 0.0;
    }
    med_gaps.sort_by(|a, b| a.total_cmp(b));
    med_gaps[med_gaps.len() / 2]
}

fn empty_beat_map(duration: f64) -> BeatMap {
    BeatMap {
        kicks: Vec::new(),
        beats: Vec::new(),
        pulse_beats: Vec::new(),
        camera_beats: Vec::new(),
        duration,
        visual_beat_count: 0,
        tempo_source: "podcast-dj-server-empty".into(),
        grid_step: 0.5,
        bpm: 120.0,
        analyzed_at: chrono::Utc::now().timestamp_millis(),
    }
}

pub fn build_beat_map_from_low_energy(
    low_energy: &[f64],
    hit_energy: &[f64],
    hop_sec: f64,
    duration_sec: f64,
) -> BeatMap {
    let n = low_energy.len().min(hit_energy.len());
    let duration = if duration_sec > 0.0 {
        duration_sec
    } else {
        n as f64 * hop_sec
    };
    if n < 20 {
        return empty_beat_map(duration);
    }

    let band_at = |arr: &[f64], idx: usize| -> f64 {
        let i = idx.min(n - 1);
        let a = arr[i.saturating_sub(1)];
        let b = arr[i];
        let c = arr[(i + 1).min(n - 1)];
        (a + b * 2.0 + c) * 0.25
    };

    let low_floor = percentile(low_energy, 0.22).max(0.0004);
    let low_mid = percentile(low_energy, 0.58).max(low_floor + 0.0002);
    let low_ref = percentile(low_energy, 0.86).max(low_mid + 0.0002);
    let low_ceil = percentile(low_energy, 0.96).max(low_ref + 0.0004);
    let hit_ref = percentile(hit_energy, 0.86).max(0.0004);

    let mut onset = vec![0.0f64; n];
    for i in 4..n {
        let prev = low_energy[i - 1] * 0.62 + low_energy[i - 2] * 0.28 + low_energy[i - 3] * 0.10;
        let low_rise = (low_energy[i] - prev).max(0.0);
        let wide_rise = ((low_energy[i] + low_energy[i - 1]) * 0.5
            - (low_energy[i - 3] + low_energy[i - 4]) * 0.5)
            .max(0.0);
        let peak_rise = (hit_energy[i] - hit_energy[i - 2] * 0.84).max(0.0);
        onset[i] = low_rise * 1.72 + wide_rise * 0.86 + peak_rise * 0.10;
    }

    let win_n = ((0.82 / hop_sec).round() as usize)
        .max(52)
        .min(n.saturating_sub(8));
    let min_gap = ((0.215 / hop_sec).round() as usize).max(18);
    let mut candidates: Vec<Candidate> = Vec::new();
    let mut sum_o = 0.0;
    let mut sq_o = 0.0;
    for &o in &onset[..win_n] {
        sum_o += o;
        sq_o += o * o;
    }

    for f in (win_n + 4)..n.saturating_sub(4) {
        let mean = sum_o / win_n as f64;
        let std = (sq_o / win_n as f64 - mean * mean).max(0.0).sqrt();
        let th = mean + std * 1.66 + low_ref * 0.0038;
        let o = onset[f];
        if o > th && o >= onset[f - 1] && o > onset[f + 1] {
            let mut peak_f = f;
            let mut peak_score = o + low_energy[f] * 0.10;
            for pf in f.saturating_sub(2)..=(f + 3).min(n - 1) {
                let ps = onset[pf] + low_energy[pf] * 0.10;
                if ps > peak_score {
                    peak_score = ps;
                    peak_f = pf;
                }
            }
            let low_tone = (band_at(low_energy, peak_f) / low_ref).min(2.6);
            let hit_tone = (band_at(hit_energy, peak_f) / hit_ref).min(2.6);
            let low_rel = clamp01(
                (band_at(low_energy, peak_f) - low_floor) / (low_ceil - low_floor).max(0.0001),
            );
            let score = (o - th) / (std + mean * 0.38 + low_ref * 0.012).max(0.0006);
            if score > 0.16 && (low_tone > 0.32 || low_rel > 0.22 || hit_tone > 0.52) {
                let power = score * 0.56
                    + clamp01((low_tone - 0.22) / 1.42).powf(0.82) * 0.34
                    + hit_tone.min(1.5) * 0.08
                    + low_rel * 0.10;
                let cand = Candidate {
                    frame: peak_f,
                    time: peak_f as f64 * hop_sec,
                    low_tone,
                    hit_tone,
                    power,
                };
                if let Some(last) = candidates.last_mut()
                    && cand.frame.saturating_sub(last.frame) < min_gap
                {
                    if cand.power > last.power {
                        *last = cand;
                    }
                } else {
                    candidates.push(cand);
                }
            }
        }
        let old = onset[f - win_n];
        let next = onset[f];
        sum_o += next - old;
        sq_o += next * next - old * old;
    }

    if candidates.is_empty() {
        return empty_beat_map(duration);
    }

    let powers: Vec<f64> = candidates.iter().map(|c| c.power).collect();
    let p30 = percentile(&powers, 0.30);
    let p50 = percentile(&powers, 0.50);
    let p90 = percentile(&powers, 0.90).max(p50 + 0.001);
    let p96 = percentile(&powers, 0.965).max(p90 + 0.001);

    let mut strong: Vec<Candidate> = candidates
        .iter()
        .copied()
        .filter(|c| c.power >= p50 && c.low_tone > 0.34)
        .collect();
    if strong.len() < 16 {
        strong = candidates.clone();
    }

    let mut global_step = estimate_step(&strong);
    if global_step <= 0.0 {
        global_step = estimate_step(&candidates);
    }
    if global_step <= 0.0 {
        global_step = 0.50;
    }
    global_step = global_step.clamp(0.32, 0.86);

    let score_phase = |anchor_time: f64, step: f64| -> f64 {
        let mut start = anchor_time;
        while start - step > 0.05 {
            start -= step;
        }
        let end = duration.min(180.0);
        let win = (step * 0.18).clamp(0.055, 0.125);
        let mut score = 0.0;
        let mut count = 0usize;
        let mut cursor = 0usize;
        let mut gt = start;
        while gt < end {
            while cursor < candidates.len() && candidates[cursor].time < gt - win {
                cursor += 1;
            }
            let mut best = 0.0f64;
            let mut pi = cursor;
            while pi < candidates.len() && candidates[pi].time <= gt + win {
                let dist = (candidates[pi].time - gt).abs();
                let s = candidates[pi].power * (1.0 - dist / win * 0.44);
                if s > best {
                    best = s;
                }
                pi += 1;
            }
            score += if best > 0.0 { best } else { -p30 * 0.08 };
            count += 1;
            gt += step;
        }
        if count > 0 {
            score / count as f64
        } else {
            f64::NEG_INFINITY
        }
    };

    let mut phase_source: Vec<Candidate> = strong
        .iter()
        .copied()
        .filter(|c| c.time < duration.min(180.0))
        .take(72)
        .collect();
    if phase_source.is_empty() && !strong.is_empty() {
        phase_source.push(strong[0]);
    }
    let mut best_anchor = phase_source.first().map(|c| c.time).unwrap_or(0.0);
    let mut best_anchor_score = f64::NEG_INFINITY;
    for c in &phase_source {
        let s = score_phase(c.time, global_step);
        if s > best_anchor_score {
            best_anchor_score = s;
            best_anchor = c.time;
        }
    }
    let half_step = global_step * 0.5;
    if half_step >= 0.31 && score_phase(best_anchor, half_step) > best_anchor_score * 1.04 {
        global_step = half_step;
    }
    let mut anchor = best_anchor;
    while anchor - global_step > 0.05 {
        anchor -= global_step;
    }

    let section_len = if duration > 3600.0 { 96.0 } else { 72.0 };
    let section_count = ((duration / section_len).ceil() as usize).max(1);
    let mut section_steps = Vec::with_capacity(section_count);
    for si in 0..section_count {
        let t0 = si as f64 * section_len;
        let t1 = (t0 + section_len).min(duration);
        let seg: Vec<Candidate> = strong
            .iter()
            .copied()
            .filter(|c| c.time >= t0 && c.time < t1)
            .collect();
        let prev_step = section_steps.last().copied().unwrap_or(global_step);
        let mut local_step = estimate_step(&seg);
        if local_step <= 0.0 {
            local_step = prev_step;
        }
        local_step = local_step.clamp(prev_step * 0.94, prev_step * 1.06);
        local_step = local_step.clamp(global_step * 0.86, global_step * 1.14);
        let blended = if section_steps.is_empty() {
            local_step
        } else {
            local_step * 0.30 + prev_step * 0.70
        };
        section_steps.push(blended);
    }

    let mut beats = Vec::new();
    let mut grid_index = 0usize;
    let mut cursor_idx = 0usize;
    let mut grid_t = anchor;
    while grid_t < duration - 0.04 {
        let sec_idx = ((grid_t / section_len).floor() as usize).min(section_steps.len() - 1);
        let local_step = section_steps[sec_idx];
        let win_sec = (local_step * 0.20).clamp(0.060, 0.135);
        while cursor_idx < candidates.len() && candidates[cursor_idx].time < grid_t - win_sec {
            cursor_idx += 1;
        }
        let mut best_cand: Option<Candidate> = None;
        let mut best_cand_score = f64::NEG_INFINITY;
        let mut ni = cursor_idx;
        while ni < candidates.len() && candidates[ni].time <= grid_t + win_sec {
            let dist = (candidates[ni].time - grid_t).abs();
            let s = candidates[ni].power * (1.0 - dist / win_sec.max(0.001) * 0.42);
            if s > best_cand_score {
                best_cand_score = s;
                best_cand = Some(candidates[ni]);
            }
            ni += 1;
        }
        let gf = ((grid_t / hop_sec).round() as usize).min(n - 1);
        let grid_low = band_at(low_energy, gf);
        let grid_hit = band_at(hit_energy, gf);
        let grid_low_tone = (grid_low / low_ref).min(2.6);
        let grid_hit_tone = (grid_hit / hit_ref).min(2.6);
        let low_tone = best_cand
            .map(|c| (grid_low_tone * 0.62).max(c.low_tone))
            .unwrap_or(grid_low_tone);
        let hit_tone = best_cand
            .map(|c| (grid_hit_tone * 0.62).max(c.hit_tone))
            .unwrap_or(grid_hit_tone);
        let dist_penalty = best_cand
            .map(|c| 1.0 - ((c.time - grid_t).abs() / win_sec).min(1.0) * 0.26)
            .unwrap_or(0.54);
        let base_power = best_cand
            .map(|c| c.power * dist_penalty)
            .unwrap_or(grid_low_tone * 0.25 + grid_hit_tone * 0.06);
        let power_rel = clamp01((base_power - p30 * 0.78) / (p96 - p30 * 0.78).max(0.001));
        let low_rel = clamp01((grid_low - low_floor) / (low_ceil - low_floor).max(0.0001));
        let kick_rel =
            clamp01(power_rel * 0.74 + low_rel * 0.22 + clamp01((hit_tone - 0.26) / 1.70) * 0.04);
        let soft_grid = (best_cand.is_none() && low_rel < 0.20) || kick_rel < 0.16;
        let slot = grid_index % 4;
        let mut combo = match slot {
            0 => "downbeat",
            1 => "push",
            2 => "drop",
            _ => "rebound",
        };
        if kick_rel > 0.84 && combo != "downbeat" {
            combo = "accent";
        }
        let visual_rel = if kick_rel > 0.76 {
            0.76 + (kick_rel - 0.76) * 0.52
        } else {
            kick_rel
        };
        let down_lift = if combo == "downbeat" {
            if visual_rel > 0.18 {
                0.016 + visual_rel * 0.036
            } else {
                visual_rel * 0.028
            }
        } else {
            0.0
        };
        let section_gate = clamp01((kick_rel - 0.10) / 0.58);
        let mut impact = (0.022 + visual_rel.powf(1.62) * 0.86 + down_lift).clamp(0.020, 0.88);
        let mut strength =
            (0.13 + visual_rel.powf(1.12) * 0.68 + down_lift * 0.70).clamp(0.12, 0.93);
        if soft_grid {
            impact *= if combo == "downbeat" { 0.48 } else { 0.30 };
            strength *= 0.58 + section_gate * 0.22;
        }
        let timing_pull = best_cand
            .map(|_| 0.24 + clamp01((kick_rel - 0.25) / 0.65) * 0.46)
            .unwrap_or(0.0);
        let source_time = best_cand
            .map(|c| grid_t * (1.0 - timing_pull) + c.time * timing_pull)
            .unwrap_or(grid_t);
        let camera_active = impact >= 0.13
            || (combo == "downbeat" && kick_rel >= 0.14)
            || (best_cand.is_some() && kick_rel >= 0.18);
        let low_mix = (0.52 + visual_rel * 0.32 + low_tone * 0.035
            - if combo == "accent" { 0.10 } else { 0.0 })
        .clamp(0.42, 0.90);
        let body_mix = (0.060
            + visual_rel * 0.12
            + if combo == "push" { 0.18 } else { 0.0 }
            + if combo == "drop" { 0.24 } else { 0.0 })
        .clamp(0.035, 0.54);
        let snap_mix = (0.026
            + if combo == "accent" { 0.40 } else { 0.0 }
            + if combo == "rebound" { 0.08 } else { 0.0 }
            + visual_rel * 0.038)
            .clamp(0.015, 0.62);

        beats.push(BeatItem {
            time: source_time,
            strength,
            confidence: (0.46 + kick_rel * 0.43 + if best_cand.is_some() { 0.08 } else { -0.03 })
                .clamp(0.44, 0.99),
            impact,
            primary: camera_active,
            camera: camera_active,
            pulse: impact > 0.16 || (combo == "downbeat" && kick_rel >= 0.18),
            tone: "podcast-dj-server-low-grid".into(),
            low: low_mix,
            body: body_mix,
            snap: snap_mix,
            mass: (low_mix * 0.72 + visual_rel.powf(1.22) * 0.24).clamp(0.36, 0.94),
            sharpness: (snap_mix * 1.18).clamp(0.03, 0.28),
            combo: combo.into(),
            step: local_step,
            index: beats.len(),
            dj: true,
            grid: true,
            kick_only: true,
            server: true,
        });
        grid_index += 1;
        grid_t += local_step;
    }

    let camera_beats: Vec<BeatItem> = beats.iter().filter(|b| b.camera).cloned().collect();
    let pulse_beats: Vec<BeatItem> = beats.iter().filter(|b| b.pulse).cloned().collect();
    let kicks: Vec<f64> = camera_beats.iter().map(|b| b.time).collect();

    BeatMap {
        kicks,
        visual_beat_count: camera_beats.len(),
        beats,
        pulse_beats,
        camera_beats,
        duration,
        tempo_source: "podcast-dj-server-rust".into(),
        grid_step: global_step,
        bpm: (60.0 / global_step).round(),
        analyzed_at: chrono::Utc::now().timestamp_millis(),
    }
}

pub fn analyze_pcm_beat_map(mono_pcm: &[f32], sample_rate: u32) -> BeatMap {
    let sr = sample_rate.max(8000) as f64;
    let hop = ((sr * 0.0116).round() as usize).max(128);
    let hop_sec = hop as f64 / sr;
    let mut hp = Biquad::new(true, 34.0, 0.707, sr);
    let mut lp = Biquad::new(false, 138.0, 0.85, sr);
    let mut hit_hp = Biquad::new(true, 90.0, 0.707, sr);
    let mut hit_lp = Biquad::new(false, 280.0, 0.85, sr);

    let mut low_energy = Vec::with_capacity(mono_pcm.len() / hop + 1);
    let mut hit_energy = Vec::with_capacity(mono_pcm.len() / hop + 1);
    for chunk in mono_pcm.chunks(hop) {
        let mut l_acc = 0.0f64;
        let mut h_acc = 0.0f64;
        for &s in chunk {
            let x = s as f64;
            let l = lp.process(hp.process(x));
            let h = hit_lp.process(hit_hp.process(x));
            l_acc += l * l;
            h_acc += h * h;
        }
        let n = chunk.len().max(1) as f64;
        low_energy.push((l_acc / n).sqrt());
        hit_energy.push((h_acc / n).sqrt());
    }
    build_beat_map_from_low_energy(
        &low_energy,
        &hit_energy,
        hop_sec,
        mono_pcm.len() as f64 / sr,
    )
}

pub fn decode_and_analyze_bytes(bytes: Vec<u8>, ext_hint: Option<&str>) -> Result<BeatMap, String> {
    decode_limited(bytes, ext_hint, None)
}

pub fn decode_limited(
    bytes: Vec<u8>,
    ext_hint: Option<&str>,
    intro: Option<f64>,
) -> Result<BeatMap, String> {
    let mss = MediaSourceStream::new(Box::new(Cursor::new(bytes)), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = ext_hint {
        hint.with_extension(ext.trim_start_matches('.'));
    }
    let probed = symphonia::default::get_probe()
        .format(
            &hint,
            mss,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|e| format!("AUDIO_PROBE_FAILED: {e}"))?;
    let mut format = probed.format;
    let track = format
        .default_track()
        .ok_or_else(|| "AUDIO_NO_DEFAULT_TRACK".to_string())?;
    let track_id = track.id;
    let sample_rate = track.codec_params.sample_rate.unwrap_or(44100);
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|e| format!("AUDIO_DECODER_FAILED: {e}"))?;

    // Keep energy per hop instead of holding hours of decoded PCM.
    let sr = sample_rate.max(8000) as f64;
    let hop = ((sr * 0.0116).round() as usize).max(128);
    let max = (intro.unwrap_or(14400.).clamp(1., 14400.) * sr) as usize;
    let mut hp = Biquad::new(true, 34., 0.707, sr);
    let mut lp = Biquad::new(false, 138., 0.85, sr);
    let mut hit_hp = Biquad::new(true, 90., 0.707, sr);
    let mut hit_lp = Biquad::new(false, 280., 0.85, sr);
    let (mut low, mut hits) = (Vec::new(), Vec::new());
    let (mut l, mut h, mut samples_seen) = (0., 0., 0usize);
    let mut sample_buf: Option<SampleBuffer<f32>> = None;
    'packets: while let Ok(packet) = format.next_packet() {
        if packet.track_id() != track_id {
            continue;
        }
        if let Ok(decoded) = decoder.decode(&packet) {
            let spec = *decoded.spec();
            let channels = spec.channels.count().max(1);
            if sample_buf.as_ref().is_some_and(|buf: &SampleBuffer<f32>| {
                buf.capacity() < decoded.capacity() * channels
            }) {
                sample_buf = None
            }
            let buf = sample_buf
                .get_or_insert_with(|| SampleBuffer::<f32>::new(decoded.capacity() as u64, spec));
            buf.copy_interleaved_ref(decoded);
            let samples = buf.samples();
            for frame in samples.chunks(channels) {
                let sum: f32 = frame.iter().copied().sum();
                let x = (sum / channels as f32) as f64;
                l += lp.process(hp.process(x)).powi(2);
                h += hit_lp.process(hit_hp.process(x)).powi(2);
                samples_seen += 1;
                if samples_seen % hop == 0 {
                    low.push((l / hop as f64).sqrt());
                    hits.push((h / hop as f64).sqrt());
                    l = 0.;
                    h = 0.;
                }
                if samples_seen >= max {
                    break 'packets;
                }
            }
        }
    }
    if samples_seen == 0 {
        return Err("NO_AUDIO_SAMPLES".into());
    }
    let tail = samples_seen % hop;
    if tail > 0 {
        low.push((l / tail as f64).sqrt());
        hits.push((h / tail as f64).sqrt());
    }
    Ok(build_beat_map_from_low_energy(
        &low,
        &hits,
        hop as f64 / sr,
        samples_seen as f64 / sr,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_120_bpm_synthetic_kick_stream() {
        let sr = 44100usize;
        let secs = 12usize;
        let mut pcm = vec![0.0f32; sr * secs];
        for beat in 0..(secs * 2) {
            let start = beat * (sr / 2);
            for i in 0..2200 {
                if start + i < pcm.len() {
                    let t = i as f32 / sr as f32;
                    let env = (-t * 24.0).exp();
                    pcm[start + i] = (2.0 * std::f32::consts::PI * 65.0 * t).sin() * env * 0.9;
                }
            }
        }
        let map = analyze_pcm_beat_map(&pcm, sr as u32);
        assert!(!map.beats.is_empty());
        assert!(
            (map.bpm - 120.0).abs() <= 4.0,
            "expected ~120 BPM, got {}",
            map.bpm
        );
    }
}
