use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DwmBounds {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DwmSurfaceState {
    pub active: bool,
    pub capture_mode: String,
    pub source_hwnd: isize,
    pub host_hwnd: isize,
    pub aligned: bool,
    pub audio_muted: bool,
    pub bounds: DwmBounds,
}

pub const ALIGNMENT_TOLERANCE_PX: i32 = 2;

pub fn bounds_aligned(a: DwmBounds, b: DwmBounds) -> bool {
    (a.x - b.x).abs() <= ALIGNMENT_TOLERANCE_PX
        && (a.y - b.y).abs() <= ALIGNMENT_TOLERANCE_PX
        && (a.width - b.width).abs() <= ALIGNMENT_TOLERANCE_PX
        && (a.height - b.height).abs() <= ALIGNMENT_TOLERANCE_PX
}

/// Manages the official Wallpaper Engine DWM live thumbnail surface in-process
/// via `dwmapi.dll`, eliminating the external PowerShell + C# WinForms host.
#[derive(Debug, Default)]
pub struct WallpaperEngineDwmManager {
    state: DwmSurfaceState,
    #[cfg(windows)]
    thumbnail_handle: isize,
}

impl WallpaperEngineDwmManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn state(&self) -> &DwmSurfaceState {
        &self.state
    }

    #[cfg(windows)]
    pub fn register_thumbnail(
        &mut self,
        host_hwnd: isize,
        source_hwnd: isize,
        bounds: DwmBounds,
    ) -> Result<&DwmSurfaceState, String> {
        use windows::Win32::Foundation::{HWND, RECT};
        use windows::Win32::Graphics::Dwm::{
            DWM_THUMBNAIL_PROPERTIES, DWM_TNP_OPACITY, DWM_TNP_RECTDESTINATION, DWM_TNP_VISIBLE,
            DwmRegisterThumbnail, DwmUpdateThumbnailProperties,
        };

        self.unregister();
        unsafe {
            let thumb =
                DwmRegisterThumbnail(HWND(host_hwnd as *mut _), HWND(source_hwnd as *mut _))
                    .map_err(|e| format!("DwmRegisterThumbnail failed: {e}"))?;
            let props = DWM_THUMBNAIL_PROPERTIES {
                dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_OPACITY,
                rcDestination: RECT {
                    left: 0,
                    top: 0,
                    right: bounds.width.max(1),
                    bottom: bounds.height.max(1),
                },
                opacity: 255,
                fVisible: true.into(),
                ..Default::default()
            };
            DwmUpdateThumbnailProperties(thumb, &props)
                .inspect_err(|_| {
                    let _ = windows::Win32::Graphics::Dwm::DwmUnregisterThumbnail(thumb);
                })
                .map_err(|e| format!("DwmUpdateThumbnailProperties failed: {e}"))?;
            self.thumbnail_handle = thumb;
        }
        self.state = DwmSurfaceState {
            active: true,
            capture_mode: "dwm-thumbnail".into(),
            source_hwnd,
            host_hwnd,
            aligned: true,
            audio_muted: false,
            bounds,
        };
        Ok(&self.state)
    }

    #[cfg(not(windows))]
    pub fn register_thumbnail(
        &mut self,
        host_hwnd: isize,
        source_hwnd: isize,
        bounds: DwmBounds,
    ) -> Result<&DwmSurfaceState, String> {
        self.state = DwmSurfaceState {
            active: true,
            capture_mode: "dwm-thumbnail".into(),
            source_hwnd,
            host_hwnd,
            aligned: true,
            audio_muted: false,
            bounds,
        };
        Ok(&self.state)
    }

    pub fn unregister(&mut self) {
        #[cfg(windows)]
        if self.thumbnail_handle != 0 {
            use windows::Win32::Graphics::Dwm::DwmUnregisterThumbnail;
            unsafe {
                let _ = DwmUnregisterThumbnail(self.thumbnail_handle);
            }
            self.thumbnail_handle = 0;
        }
        self.state.active = false;
        self.state.source_hwnd = 0;
    }
}

impl Drop for WallpaperEngineDwmManager {
    fn drop(&mut self) {
        self.unregister();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alignment_tolerance_matches_2px_contract() {
        let a = DwmBounds {
            x: 100,
            y: 100,
            width: 1920,
            height: 1080,
        };
        let b = DwmBounds {
            x: 102,
            y: 98,
            width: 1921,
            height: 1079,
        };
        let c = DwmBounds {
            x: 105,
            y: 100,
            width: 1920,
            height: 1080,
        };
        assert!(bounds_aligned(a, b));
        assert!(!bounds_aligned(a, c));
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Visual {
    pub opacity: f64,
    pub x: f64,
    pub y: f64,
    pub scale: f64,
}
impl Default for Visual {
    fn default() -> Self {
        Self {
            opacity: 1.,
            x: 0.,
            y: 0.,
            scale: 1.08,
        }
    }
}
impl Visual {
    pub fn destination(&self, width: i32, height: i32) -> [i32; 4] {
        let x = self.x.clamp(-0.5, 0.5) * 2.;
        let y = self.y.clamp(-0.5, 0.5) * 2.;
        let scale = self
            .scale
            .clamp(1., 1.6)
            .max(1. + x.abs().max(y.abs()) * 0.18);
        let travel = |length: i32| ((scale - 1.) * length as f64 / 2.).ceil() as i32;
        let (dx, dy) = (travel(width), travel(height));
        let l = (dx as f64 * x).round() as i32 - dx;
        let t = (dy as f64 * y).round() as i32 - dy;
        [l, t, l + width + dx * 2, t + height + dy * 2]
    }

    // DWM can draw an oversized destination past the host window's edges.
    // Apply pan/zoom to the input pixels instead, always filling a bounded
    // destination of exactly the client size.
    #[cfg(any(windows, test))]
    fn crop(self, width: i32, height: i32, sw: i32, sh: i32) -> [i32; 4] {
        let [l, t, r, b] = self.destination(width, height);
        let axis = |start: i32, end: i32, visible: i32, pixels: i32| {
            let ratio = pixels as f64 / (end - start) as f64;
            let a = ((-start as f64 * ratio).floor() as i32).clamp(0, pixels - 1);
            let b = (((visible - start) as f64 * ratio).ceil() as i32).clamp(a + 1, pixels);
            (a, b)
        };
        let (left, right) = axis(l, r, width, sw);
        let (top, bottom) = axis(t, b, height, sh);
        [left, top, right, bottom]
    }

    #[cfg(any(windows, test))]
    fn pointer(self, size: (i32, i32), source: (i32, i32), x: u16, y: u16) -> (isize, isize) {
        let [l, t, r, b] = self.crop(size.0, size.1, source.0, source.1);
        // The renderer encodes each axis as an unsigned 16-bit fraction.
        let pixel = |a: i32, end: i32, unit: u16| {
            (a + (f64::from(unit) / 65535. * (end - a - 1) as f64).round() as i32) as isize
        };
        (pixel(l, r, x), pixel(t, b, y))
    }
}
#[test]
fn pointer_follows_visible_crop_including_last_pixel() {
    let visual = Visual {
        x: 0.5,
        y: -0.5,
        scale: 1.5,
        ..Default::default()
    };
    let point = |x, y| visual.pointer((800, 600), (1200, 900), x, y);
    assert_eq!(point(0, 0), (0, 300));
    assert_eq!(point(16384, 49151), (200, 749));
    assert_eq!(point(32768, 32768), (400, 600));
    assert_eq!(point(65535, 65535), (799, 899));
}
#[test]
fn offsets_never_expose_outside_thumbnail() {
    for x in [-1., 0., 0.5] {
        let [l, t, r, b] = Visual {
            x,
            y: -x,
            scale: 1.,
            ..Default::default()
        }
        .destination(1001, 721);
        assert!(l <= 0 && t <= 0 && r >= 1001 && b >= 721);
    }
}

#[test]
fn source_crop_stays_bounded_across_fullscreen_restore() {
    let normal = Visual {
        scale: 1.,
        ..Default::default()
    };
    assert_eq!(normal.crop(1280, 720, 2560, 1440), [0, 0, 2560, 1440]);
    for x in [-0.5, 0., 0.5] {
        let style = Visual {
            x,
            y: -x,
            scale: 1.6,
            ..normal
        };
        let initial = style.crop(1280, 720, 1920, 1080);
        for (w, h) in [(2560, 1440), (1001, 721), (1280, 720)] {
            let [l, t, r, b] = style.crop(w, h, 1920, 1080);
            assert!(0 <= l && l < r && r <= 1920 && 0 <= t && t < b && b <= 1080);
            if w == 1280 {
                assert_eq!([l, t, r, b], initial);
            }
        }
    }
    assert_eq!(
        Visual::default().crop(1000, 500, 1082, 542),
        [41, 21, 1041, 521]
    );
}

#[cfg(windows)]
pub mod host {
    use super::*;
    use crate::glass::{Geometry, Lens};
    use std::{
        path::{Path, PathBuf},
        sync::{
            Arc,
            atomic::{AtomicU64, Ordering},
        },
    };
    use std::{sync::mpsc, time::Duration};
    use windows::{
        Win32::{Foundation::*, Graphics::Dwm::*, UI::WindowsAndMessaging::*},
        core::{PCWSTR, w},
    };

    fn client_bounds(main: HWND) -> Option<RECT> {
        let mut rect = RECT::default();
        let mut origin = POINT::default();
        unsafe {
            GetClientRect(main, &mut rect).ok()?;
            if !windows::Win32::Graphics::Gdi::ClientToScreen(main, &mut origin).as_bool()
                || rect.right <= 0
                || rect.bottom <= 0
            {
                return None;
            }
        }
        Some(RECT {
            left: origin.x,
            top: origin.y,
            right: origin.x + rect.right,
            bottom: origin.y + rect.bottom,
        })
    }

    // Match only the signed installation that was launched for this session.
    // A running 32-bit instance can accept a command from the 64-bit client.
    fn source_process(hwnd: HWND, exe: &Path) -> Option<u32> {
        use std::os::windows::ffi::OsStringExt;
        use windows::{Win32::System::Threading::*, core::PWSTR};
        let mut pid = 0;
        let mut path = vec![0u16; 32768];
        let mut len = path.len() as u32;
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let read = QueryFullProcessImageNameW(
                process,
                PROCESS_NAME_FORMAT(0),
                PWSTR(path.as_mut_ptr()),
                &mut len,
            );
            let _ = CloseHandle(process);
            read.ok()?;
        }
        let image = PathBuf::from(std::ffi::OsString::from_wide(&path[..len as usize]))
            .canonicalize()
            .ok()?;
        let expected = exe.canonicalize().ok()?;
        (image == expected
            || (image.parent() == expected.parent() && crate::engine_trust::verified(&image)))
        .then_some(pid)
    }

    pub enum Event {
        Style(Visual),
        Pointer(u16, u16),
        Glass(Geometry),
        Realign,
    }
    pub struct Host(mpsc::Sender<Event>);
    impl Host {
        pub fn send(&self, event: Event) -> bool {
            self.0.send(event).is_ok()
        }
        pub fn launch(
            parent: isize,
            title: String,
            exe: PathBuf,
            sequence: Arc<AtomicU64>,
            request: u64,
        ) -> Option<Self> {
            let (tx, rx) = mpsc::channel();
            let (done, ready) = mpsc::sync_channel(1);
            std::thread::spawn(move || {
                let mut name: Vec<u16> = title.encode_utf16().chain([0]).collect();
                let started = std::time::Instant::now();
                let (source, pid) = loop {
                    if sequence.load(Ordering::Acquire) != request
                        || started.elapsed() >= Duration::from_secs(8)
                    {
                        return;
                    }
                    if let Ok(h) = unsafe { FindWindowW(PCWSTR::null(), PCWSTR(name.as_ptr())) } {
                        let mut bounds = RECT::default();
                        if unsafe { GetClientRect(h, &mut bounds) }.is_ok()
                            && bounds.right > 1
                            && bounds.bottom > 1
                        {
                            let Some(pid) = source_process(h, &exe) else {
                                return;
                            };
                            break (h, pid);
                        }
                    }
                    std::thread::sleep(Duration::from_millis(
                        if started.elapsed().as_millis() < 600 {
                            16
                        } else {
                            50
                        },
                    ));
                };
                let mut scene = crate::scene_window::Source::new(source, pid, name);
                loop {
                    if sequence.load(Ordering::Acquire) != request {
                        return;
                    }
                    match scene.park() {
                        Ok(true) => break,
                        Ok(false) => std::thread::sleep(Duration::from_millis(32)),
                        Err(()) => return,
                    }
                }
                name = format!("Mineradio-Glass-{title}")
                    .encode_utf16()
                    .chain([0])
                    .collect();
                unsafe {
                    let main = HWND(parent as _);
                    let Ok(host) = CreateWindowExW(
                        WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
                        w!("STATIC"),
                        PCWSTR(name.as_ptr()),
                        WS_POPUP | WINDOW_STYLE(4),
                        0,
                        0,
                        1,
                        1,
                        HWND::default(),
                        HMENU::default(),
                        HINSTANCE::default(),
                        None,
                    ) else {
                        return;
                    };
                    let mut manager = WallpaperEngineDwmManager::new();
                    if manager
                        .register_thumbnail(
                            host.0 as _,
                            source.0 as _,
                            DwmBounds {
                                width: 1,
                                height: 1,
                                ..Default::default()
                            },
                        )
                        .is_ok()
                    {
                        let mut style = Visual::default();
                        let mut geometry = Geometry::default();
                        let mut lens: Option<Lens> = None;
                        let mut lens_attempted = false;
                        let mut last = None;
                        let mut host_clip = None;
                        let mut first = true;
                        let mut position_failures = 0;
                        let mut msg = MSG::default();
                        loop {
                            while PeekMessageW(&mut msg, HWND::default(), 0, 0, PM_REMOVE).as_bool()
                            {
                                let _ = DispatchMessageW(&msg);
                            }
                            if !IsWindow(main).as_bool()
                                || !IsWindow(host).as_bool()
                                || scene.park().is_err()
                            {
                                break;
                            }
                            let mut src = RECT::default();
                            if GetClientRect(source, &mut src).is_err() {
                                break;
                            }
                            let rect = client_bounds(main).unwrap_or_default();
                            let show = IsWindowVisible(main).as_bool()
                                && !IsIconic(main).as_bool()
                                && rect.right > rect.left
                                && rect.bottom > rect.top
                                && src.right > 0
                                && src.bottom > 0;
                            let (width, height) = (
                                (rect.right - rect.left).max(1),
                                (rect.bottom - rect.top).max(1),
                            );
                            let bounds = (rect, src, show);
                            let mut actual = RECT::default();
                            let drifted = show
                                && (!IsWindowVisible(host).as_bool()
                                    || GetWindowRect(host, &mut actual).is_err()
                                    || actual != rect);
                            if show
                                && let Some(clip) = crate::corners::Clip::measure(parent)
                                    .map(|c| c.fit(width, height))
                                && host_clip != Some(clip)
                                && clip.apply(host.0 as isize)
                            {
                                host_clip = Some(clip);
                            }
                            let anchor = GetAncestor(main, GA_ROOT);
                            let above = lens.as_ref().map_or(anchor, |l| l.above(anchor));
                            let stacked = GetWindow(above, GW_HWNDNEXT).ok() == Some(host)
                                && (above == anchor
                                    || GetWindow(anchor, GW_HWNDNEXT).ok() == Some(above));
                            if last != Some(bounds) || drifted || (show && !stacked) {
                                if !lens_attempted && geometry.active && show {
                                    lens_attempted = true;
                                    lens = Lens::new(source);
                                }
                                if let Some(lens) = &mut lens {
                                    lens.update(anchor, rect, geometry, style, show);
                                }
                                let above = lens.as_ref().map_or(anchor, |l| l.above(anchor));
                                if show {
                                    if SetWindowPos(
                                        host,
                                        above,
                                        rect.left,
                                        rect.top,
                                        width,
                                        height,
                                        SWP_NOACTIVATE | SWP_SHOWWINDOW,
                                    )
                                    .is_err()
                                    {
                                        // Don't cache a failed restore with a full-screen host.
                                        let _ = ShowWindow(host, SW_HIDE);
                                        if let Some(lens) = &mut lens {
                                            lens.update(anchor, rect, geometry, style, false);
                                        }
                                        position_failures += 1;
                                        if position_failures >= 8 {
                                            break;
                                        }
                                        last = None;
                                        std::thread::sleep(Duration::from_millis(32));
                                        continue;
                                    }
                                } else {
                                    let _ = ShowWindow(host, SW_HIDE);
                                }
                                let [left, top, right, bottom] =
                                    style.crop(width, height, src.right.max(1), src.bottom.max(1));
                                let props = DWM_THUMBNAIL_PROPERTIES {
                                    dwFlags: DWM_TNP_RECTDESTINATION
                                        | DWM_TNP_RECTSOURCE
                                        | DWM_TNP_OPACITY
                                        | DWM_TNP_VISIBLE
                                        | DWM_TNP_SOURCECLIENTAREAONLY,
                                    rcDestination: RECT {
                                        left: 0,
                                        top: 0,
                                        right: width,
                                        bottom: height,
                                    },
                                    rcSource: RECT {
                                        left,
                                        top,
                                        right,
                                        bottom,
                                    },
                                    opacity: (style.opacity.clamp(0.15, 1.) * 255.).round() as u8,
                                    fVisible: show.into(),
                                    fSourceClientAreaOnly: true.into(),
                                    ..Default::default()
                                };
                                if DwmUpdateThumbnailProperties(manager.thumbnail_handle, &props)
                                    .is_err()
                                {
                                    break;
                                }
                                if first {
                                    first = false;
                                    if done.send(()).is_err() {
                                        break;
                                    }
                                }
                                position_failures = 0;
                                last = Some(bounds);
                            }
                            match rx.recv_timeout(Duration::from_millis(if show {
                                32
                            } else {
                                180
                            })) {
                                Ok(Event::Style(s)) => {
                                    style = s;
                                    last = None;
                                }
                                Ok(Event::Realign) => last = None,
                                Ok(Event::Glass(next)) => {
                                    if geometry != next {
                                        geometry = next;
                                        last = None;
                                    }
                                }
                                Ok(Event::Pointer(x, y)) => {
                                    let mut client = RECT::default();
                                    if show
                                        && let Some(input) = scene.input_window()
                                        && GetClientRect(input, &mut client).is_ok()
                                        && client.right > 0
                                        && client.bottom > 0
                                    {
                                        let (x, y) = style.pointer(
                                            (width, height),
                                            (client.right, client.bottom),
                                            x,
                                            y,
                                        );
                                        let _ = PostMessageW(
                                            input,
                                            WM_MOUSEMOVE,
                                            WPARAM(0),
                                            LPARAM((y << 16) | (x & 65535)),
                                        );
                                    }
                                }
                                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                                _ => {}
                            }
                        }
                        manager.unregister();
                    }
                    let _ = DestroyWindow(host);
                }
            });
            ready
                .recv_timeout(Duration::from_secs(9))
                .ok()
                .map(|_| Self(tx))
        }
    }
}
