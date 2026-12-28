use serde_json::Value;
#[cfg(all(feature = "tauri-desktop", windows))]
use serde_json::json;
use std::path::Path;
const MAX_BYTES: usize = 12 * 1024 * 1024;

fn checked(text: &str) -> Result<&str, String> {
    let text = text.trim_start_matches('\u{feff}');
    if text.len() > MAX_BYTES || !serde_json::from_str::<Value>(text).is_ok_and(|v| v.is_object()) {
        return Err("存档需要是 12 MB 以内的 JSON 对象".into());
    }
    Ok(text)
}

fn name(input: &str) -> String {
    let stem = input
        .trim()
        .trim_end_matches(".json")
        .trim_matches([' ', '.']);
    let mut safe: String = stem
        .chars()
        .take(80)
        .map(|c| {
            if c.is_control() || r#"\/:*?"<>|"#.contains(c) {
                '-'
            } else {
                c
            }
        })
        .collect();
    if safe.is_empty() {
        safe = "Mineradio 用户存档".into();
    }
    format!("{safe}.json")
}

pub(crate) fn is_json(path: &Path) -> bool {
    path.extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("json"))
}

pub(crate) fn read(path: &Path) -> Result<String, String> {
    use std::io::Read;
    let mut text = String::new();
    std::fs::File::open(path)
        .and_then(|f| f.take((MAX_BYTES + 1) as u64).read_to_string(&mut text))
        .map_err(|e| e.to_string())?;
    Ok(checked(&text)?.into())
}

#[cfg(feature = "tauri-desktop")]
#[tauri::command]
pub async fn fx_archive(payload: Option<Value>) -> Result<Value, String> {
    #[cfg(windows)]
    return tauri::async_runtime::spawn_blocking(move || {
        let dialog = rfd::FileDialog::new().add_filter("JSON", &["json"]);
        let cancelled = json!({"ok":false,"canceled":true});
        if let Some(data) = payload {
            let fallback;
            let text = if let Some(t) = data["text"].as_str() {
                t
            } else {
                fallback =
                    serde_json::to_string_pretty(&data["data"]).map_err(|e| e.to_string())?;
                &fallback
            };
            let text = checked(text)?;
            let Some(path) = dialog
                .set_title("导出 Mineradio 存档")
                .set_file_name(name(data["defaultName"].as_str().unwrap_or("")))
                .save_file()
            else {
                return Ok(cancelled);
            };
            if !is_json(&path) {
                return Err("请保存为 JSON 文件".to_string());
            }
            std::fs::write(&path, text).map_err(|e| e.to_string())?;
            Ok(json!({"ok":true,"filePath":path}))
        } else {
            let Some(path) = dialog.set_title("导入 Mineradio 存档").pick_file() else {
                return Ok(cancelled);
            };
            if !is_json(&path) {
                return Err("请选择 JSON 文件".to_string());
            }
            let text = read(&path)?;
            Ok(json!({"ok":true,"filePath":path,"text":text}))
        }
    })
    .await
    .map_err(|e| e.to_string())?;
    #[cfg(not(windows))]
    Err("当前系统没有 Windows 存档对话框".into())
}

#[test]
fn json_archive_is_bounded_and_has_no_renderer_supplied_path() {
    assert!(is_json(Path::new("archive.JSON")));
    assert!(!is_json(Path::new("archive.json.exe")));
    assert_eq!(
        checked("\u{feff}{\"snapshot\":{}}").unwrap(),
        "{\"snapshot\":{}}"
    );
    assert!(checked("[]").is_err());
    assert!(checked("{").is_err());
    assert!(checked(&" ".repeat(MAX_BYTES + 1)).is_err());
    assert!(!name("../bad\\name:*.json").contains(['/', '\\', ':', '*']));
    assert_eq!(name("设置.json"), "设置.json");
}
