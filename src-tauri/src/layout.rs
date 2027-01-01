// Electron 2.2.4 getWindowedBounds uses logical screen/work-area sizes.
#[derive(Debug, PartialEq)]
struct Placement {
    min: [u32; 2],
    size: [u32; 2],
    offset: [u32; 2],
}
fn windowed([sw, sh]: [u32; 2], [aw, ah]: [u32; 2]) -> Placement {
    let (aw, ah) = (aw as f64, ah as f64);
    let portrait = ah > aw * 1.12;
    let margin = (aw.min(ah) * 0.04).round().min(32.);
    let available = |v: f64, floor: f64| (v - margin.max(floor)).max(360.);
    let min_w = available(aw, 8.).min(if portrait { 540. } else { 960. });
    let min_h = available(ah, 8.).min(if portrait { 720. } else { 540. });
    let (max_w, max_h) = (available(aw, 12.), available(ah, 12.));
    let ratio = if portrait {
        (aw / ah.max(1.)).clamp(0.52, 0.82)
    } else {
        16. / 9.
    };
    let mut w = if portrait {
        max_w.min((aw * 0.92).round())
    } else {
        (sw as f64 * 0.75).round()
    };
    let mut h = (w / ratio).round();
    let desired_h = if portrait {
        max_h.min((ah * 0.88).round())
    } else {
        (sh as f64 * 0.75).round()
    };
    if h > desired_h {
        h = desired_h;
        w = (h * ratio).round();
    }
    if w < min_w && max_w >= min_w {
        w = min_w;
        if !portrait {
            h = (w / ratio).round();
        }
    }
    if h < min_h && max_h >= min_h {
        h = min_h;
        if !portrait {
            w = (h * ratio).round();
        }
    }
    if w > max_w {
        w = max_w;
        if !portrait {
            h = (w / ratio).round();
        }
    }
    if h > max_h {
        h = max_h;
        if !portrait {
            w = (h * ratio).round();
        }
    }
    w = w.clamp(1., max_w);
    h = h.clamp(1., max_h);
    Placement {
        min: [min_w as u32, min_h as u32],
        size: [w as u32, h as u32],
        offset: [
            ((aw - w) / 2.).round() as u32,
            ((ah - h) / 2.).round() as u32,
        ],
    }
}

// Match Electron's logical lyric bounds, then add the monitor's physical origin.
pub fn lyrics_bounds(
    [x, y]: [i32; 2],
    [width, height]: [u32; 2],
    scale: f64,
    ratio: f64,
) -> ([i32; 2], [u32; 2]) {
    let sw = width as f64 / scale;
    let sh = height as f64 / scale;
    let w = (sw * 0.72)
        .max(880.)
        .min(sw - 96.)
        .round()
        .max(320.)
        .min(sw);
    let h = (sh * 0.38)
        .clamp(340., 560.)
        .min(sh - 96.)
        .round()
        .max(180.)
        .min(sh);
    let left = ((sw - w) / 2.).round();
    let top = (sh * ratio.clamp(0.08, 0.92) - h / 2.)
        .round()
        .clamp(0., sh - h);
    (
        [
            x + (left * scale).round() as i32,
            y + (top * scale).round() as i32,
        ],
        [(w * scale).round() as u32, (h * scale).round() as u32],
    )
}

#[test]
fn lyric_position_tracks_ratio_on_scaled_secondary_displays() {
    let bounds = |ratio| lyrics_bounds([-2880, -120], [2880, 1620], 1.5, ratio);
    let ([x, top], [w, h]) = bounds(0.08);
    assert_eq!((x, top, w, h), (-2476, -120, 2073, 615));
    assert_eq!(bounds(0.5).0[1], 383);
    assert_eq!(bounds(0.92).0[1], 885);
}

#[cfg(feature = "tauri-desktop")]
pub fn place(win: &tauri::WebviewWindow, monitor: &tauri::Monitor) -> tauri::Result<()> {
    let scale = monitor.scale_factor();
    let area = monitor.work_area();
    let logical = |size: tauri::PhysicalSize<u32>| {
        let s = size.to_logical::<u32>(scale);
        [s.width, s.height]
    };
    let Placement {
        min: [mw, mh],
        size: [w, h],
        offset: [x, y],
    } = windowed(logical(*monitor.size()), logical(area.size));
    // Use the target monitor's physical origin even with different DPIs.
    let pixels = |n: u32| (n as f64 * scale).round() as i32;
    win.set_min_size(Some(tauri::LogicalSize::new(mw, mh)))?;
    win.set_size(tauri::PhysicalSize::new(pixels(w) as u32, pixels(h) as u32))?;
    win.set_position(tauri::PhysicalPosition::new(
        area.position.x + pixels(x),
        area.position.y + pixels(y),
    ))
}

#[cfg(feature = "tauri-desktop")]
pub fn display_state(win: &tauri::WebviewWindow, state: &mut serde_json::Value) {
    use serde_json::json;
    let Ok(Some(current)) = win.current_monitor() else {
        return;
    };
    let p = current.position();
    let size = current.size();
    let primary = win.primary_monitor().ok().flatten();
    let mut left = false;
    let mut right = false;
    for other in win.available_monitors().unwrap_or_default() {
        let at = other.position();
        let os = other.size();
        if at.y < p.y + size.height as i32 && p.y < at.y + os.height as i32 {
            left |= (at.x + os.width as i32 - p.x).abs() <= 2;
            right |= (p.x + size.width as i32 - at.x).abs() <= 2;
        }
    }
    state["isPrimaryDisplay"] = json!(primary.as_ref().is_none_or(|m| m.position() == p));
    state["displayId"] = json!(current.name());
    state["primaryDisplayId"] = json!(primary.as_ref().and_then(|m| m.name()));
    state["hasDisplayOnLeft"] = json!(left);
    state["hasDisplayOnRight"] = json!(right);
    state["displayBounds"] = json!({"x":p.x,"y":p.y,"width":size.width,"height":size.height});
}

#[test]
fn matches_electron_window_placements() {
    for [sw, sh, aw, ah, mw, mh, w, h, x, y] in
        serde_json::from_str::<Vec<[u32; 10]>>(include_str!("../../tests/window-placements.json"))
            .unwrap()
    {
        assert_eq!(
            windowed([sw, sh], [aw, ah]),
            Placement {
                min: [mw, mh],
                size: [w, h],
                offset: [x, y]
            }
        );
    }
}
