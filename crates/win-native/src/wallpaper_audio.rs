//! Wallpaper Engine project controls, matching desktop/wallpaper-engine-library.js.
//! Audio-driven visual effects must remain active when muting a scene.
use regex::Regex;
use serde_json::{Value, json};
use std::sync::LazyLock;

static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<[^>]{0,512}>|&nbsp;|&#160;").unwrap());
static DECIBEL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\bdb\b|decibel|分贝").unwrap());
static CONTROL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r"\b(?:volume|muted?|silent|(?:audio|sound|music)\s*(?:volume|level|gain|enabled?|toggle)|music\s*size)\b|音量|静音|无声|(?:音乐|声音|音效)(?:大小|开关)"
).unwrap()
});
static AUDIO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r"^(?:background\s*(?:audio|music|sound)|背景(?:音频|音乐|声音)|(?:audio|music|sound|bgm|音频|音乐|声音)(?:[\s,，、/_-]*(?:audio|music|sound|bgm|音频|音乐|声音|\d+))*)$"
).unwrap()
});
static VISUAL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r"visuali[sz]|bars?|ring|pulse|threshold|sensitiv|intensity|colou?r|opacity|transparen|bounce|flicker|album|information|response|reactive|frequency|spectrum|wave|note|可视|频谱|跳动|闪烁|响应|颜色|透明|专辑|封面|信息"
).unwrap()
});
static OFF: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:none|off|muted?|silent|disabled?)\b|关闭|静音|无声|不要音乐|无音乐").unwrap()
});

fn safe_token(key: &str, limit: usize) -> bool {
    !key.is_empty()
        && key.len() <= limit
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
}

fn label(text: &Value) -> String {
    TAG.replace_all(text.as_str().unwrap_or(""), " ")
        .trim()
        .chars()
        .take(160)
        .collect::<String>()
        .to_ascii_lowercase()
}

fn audio_controls(project: &Value) -> impl Iterator<Item = (&str, &Value)> {
    project
        .pointer("/general/properties")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter(|(key, p)| {
            p.is_object()
                && safe_token(key, 128)
                && !matches!(
                    key.to_ascii_lowercase().as_str(),
                    "__proto__" | "prototype" | "constructor"
                )
        })
        .take(256)
        .filter_map(|(key, p)| {
            let name = key.to_ascii_lowercase();
            let text = label(&p["text"]);
            let hint = format!("{} {text}", name.replace(['_', '-', '.'], " "));
            let flat = name.replace(['_', '-', '.'], "");
            let explicit = CONTROL.is_match(&hint)
                || matches!(
                    flat.as_str(),
                    "dbvolume"
                        | "muteaudio"
                        | "audiomute"
                        | "mutemusic"
                        | "musicmute"
                        | "soundmute"
                        | "audioenable"
                        | "audioenabled"
                        | "musicenable"
                        | "musicenabled"
                        | "soundenable"
                        | "soundenabled"
                        | "bgmenable"
                        | "bgmenabled"
                );
            let named = matches!(
                flat.as_str(),
                "volume"
                    | "musicvolume"
                    | "audiovolume"
                    | "soundvolume"
                    | "bgmvolume"
                    | "music"
                    | "audio"
                    | "sound"
                    | "bgm"
            );
            (explicit || (!VISUAL.is_match(&hint) && (named || AUDIO.is_match(&text))))
                .then_some((key.as_str(), p))
        })
}

pub fn analyze_scene_mute_properties(project: &Value) -> Vec<String> {
    audio_controls(project)
        .map(|(key, _)| key.to_owned())
        .collect()
}

fn quiet_value(key: &str, property: &Value) -> Option<Value> {
    let hint = format!("{} {}", key.to_ascii_lowercase(), label(&property["text"]));
    let kind = property["type"].as_str().unwrap_or("").to_ascii_lowercase();
    if kind == "combo" {
        let options = property["options"].as_array()?.iter().take(64);
        let choice = options
            .clone()
            .find(|o| OFF.is_match(&label(&o["label"])))
            .or_else(|| {
                options
                    .into_iter()
                    .find(|o| o["value"] == "0" || o["value"] == 0)
            })?;
        return match &choice["value"] {
            Value::Number(_) | Value::Bool(_) => Some(choice["value"].clone()),
            Value::String(s) if safe_token(s.trim(), 64) => Some(s.trim().into()),
            _ => None,
        };
    }
    let mute = ["mute", "silent", "静音", "无声"]
        .iter()
        .any(|s| hint.contains(s));
    if kind == "bool" || property["value"].is_boolean() || (kind.is_empty() && mute) {
        return Some(mute.into());
    }
    if kind == "slider"
        || property["value"].is_number()
        || (kind.is_empty() && hint.contains("volume"))
    {
        let number = |v: &Value| {
            v.as_f64()
                .or_else(|| v.as_str()?.parse().ok())
                .filter(|n| n.is_finite())
        };
        let min = number(&property["min"]);
        let max = number(&property["max"]);
        let db = key.to_ascii_lowercase().replace(['_', '-', '.'], "") == "dbvolume"
            || DECIBEL.is_match(&hint)
            || (min.is_some_and(|v| v < 0.) && max.is_some_and(|v| v <= 0.));
        let value = if db {
            min.unwrap_or(-60.)
        } else {
            min.unwrap_or(0.).max(0.)
        };
        return Some(if value.fract() == 0. {
            (value as i64).into()
        } else {
            value.into()
        });
    }
    None
}

pub fn silent_properties(project: &Value) -> Value {
    let mut settings = json!({"volume":0});
    for (key, p) in audio_controls(project) {
        if !key.eq_ignore_ascii_case("volume")
            && let Some(value) = quiet_value(key, p)
        {
            settings[key] = value;
            // The native control API accepts up to 32 project overrides plus volume.
            if settings.as_object().unwrap().len() == 33 {
                break;
            }
        }
    }
    settings
}

#[test]
fn matches_electron_scene_fixture_without_disabling_visualizer() {
    // Same controls as scripts/check-wallpaper-engine-library.js
    let project = json!({"general":{"properties":{
        "dbVolume":{"type":"slider","min":-60,"max":0,"value":-6},
        "muteAudio":{"type":"bool","value":false},
        "newproperty":{"text":"音乐大小","type":"slider","min":0,"max":1,"value":0.55},
        "music":{"text":"Music","type":"combo","value":"1","options":[{"label":"None","value":"0"},{"label":"Track","value":"1"}]},
        "music_enabled":{"type":"bool","value":true},
        "audio":{"text":"Audio visualizer","type":"bool","value":true},
        "tearSwitch":{"text":"眼泪开关","type":"bool","value":true}
    }}});
    assert_eq!(analyze_scene_mute_properties(&project).len(), 5);
    assert_eq!(
        silent_properties(&project),
        json!({"volume":0,"dbVolume":-60,"muteAudio":true,
        "newproperty":0,"music":"0","music_enabled":false})
    );
}

#[test]
fn uses_decibel_minimum_and_explicit_off_choices() {
    let project = json!({"general":{"properties":{
        "music_volume":{"type":"slider","min":"-80","max":"0","value":-6},
        "bgm":{"type":"combo","value":0,"options":[{"label":"播放","value":0},{"label":"关闭","value":2}]},
        "sound":{"type":"bool","text":"频谱","value":true},
        "test":{"type":"bool","text":"<b>音效开关</b>"},
        "bad":{"type":"combo","text":"音乐","options":[{"label":"关闭","value":"not a token"}]}
    }}});
    assert_eq!(
        silent_properties(&project),
        json!({"volume":0,"music_volume":-80,"bgm":2,"test":false})
    );
}
