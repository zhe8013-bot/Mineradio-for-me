use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::OnceLock;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LrcLine {
    pub time: f64,
    pub text: String,
    pub normalized: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SectionAnchor {
    pub kind: String,
    pub section_type: String,
    pub time: f64,
    pub text: String,
    pub repeats: usize,
    pub score: f64,
}

fn lrc_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^\[(\d{1,2}):(\d{2})(?:[.:](\d{1,3}))?\]\s*(.*)$").unwrap())
}

fn normalize_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut prev_space = true;
    for ch in text.chars() {
        if ch.is_alphanumeric() {
            for lc in ch.to_lowercase() {
                out.push(lc);
            }
            prev_space = false;
        } else if !prev_space {
            out.push(' ');
            prev_space = true;
        }
    }
    out.trim().to_string()
}

pub fn parse_lrc(raw: &str) -> Vec<LrcLine> {
    let re = lrc_regex();
    let mut lines = Vec::new();
    for line in raw.lines() {
        let Some(caps) = re.captures(line.trim()) else {
            continue;
        };
        let mm: f64 = caps[1].parse().unwrap_or(0.0);
        let ss: f64 = caps[2].parse().unwrap_or(0.0);
        let frac_str = caps.get(3).map(|m| m.as_str()).unwrap_or("0");
        let frac: f64 = format!("0.{frac_str}").parse().unwrap_or(0.0);
        let lyric = caps[4].split_whitespace().collect::<Vec<_>>().join(" ");
        if lyric.is_empty() {
            continue;
        }
        lines.push(LrcLine {
            time: mm * 60.0 + ss + frac,
            normalized: normalize_text(&lyric),
            text: lyric,
        });
    }
    lines.sort_by(|a, b| a.time.total_cmp(&b.time));
    lines
}

pub fn find_section_entries(lines: &[LrcLine], prefer_after: f64) -> Vec<SectionAnchor> {
    let mut groups: HashMap<&str, Vec<&LrcLine>> = HashMap::new();
    for line in lines {
        if line.normalized.chars().count() < 4 {
            continue;
        }
        groups.entry(&line.normalized).or_default().push(line);
    }

    let mut repeated: Vec<SectionAnchor> = groups
        .values()
        .filter(|g| g.len() >= 2)
        .flat_map(|g| {
            let repeats = g.len();
            g.iter().map(move |line| {
                let word_bonus = line.normalized.split_whitespace().count().min(4) as f64;
                SectionAnchor {
                    kind: "section-entry".into(),
                    section_type: "repeated-vocal".into(),
                    time: line.time,
                    text: line.text.clone(),
                    repeats,
                    score: repeats as f64 * 10.0
                        + if line.time >= prefer_after { 3.0 } else { 0.0 }
                        + word_bonus,
                }
            })
        })
        .filter(|a| a.time >= prefer_after)
        .collect();

    let pre_sections: Vec<SectionAnchor> = repeated
        .iter()
        .filter_map(|cand| {
            let anchor = lines
                .iter()
                .rev()
                .find(|l| l.time < cand.time && l.time >= cand.time - 16.0)?;
            Some(SectionAnchor {
                kind: "section-entry".into(),
                section_type: "pre-section".into(),
                time: anchor.time,
                text: anchor.text.clone(),
                repeats: cand.repeats,
                score: cand.score - 1.0,
            })
        })
        .collect();

    repeated.extend(pre_sections);
    if !repeated.is_empty() {
        repeated.sort_by(|a, b| {
            b.score
                .total_cmp(&a.score)
                .then_with(|| a.time.total_cmp(&b.time))
        });
        return repeated;
    }

    if let Some(fb) = lines
        .iter()
        .find(|l| l.time >= prefer_after)
        .or_else(|| lines.first())
    {
        return vec![SectionAnchor {
            kind: "section-candidate".into(),
            section_type: "timed-entry".into(),
            time: fb.time,
            text: fb.text.clone(),
            repeats: 1,
            score: 0.0,
        }];
    }
    Vec::new()
}
