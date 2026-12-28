// Only installed on the transparent main window. Tao rebuilds WS_CAPTION
// on first show as well as on fullscreen restore, even with decorations(false).
// A zero non-client inset alone does not prevent classic GDI frame painting.
use windows::Win32::{
    Foundation::*,
    Graphics::{Dwm::*, Gdi::*},
    UI::{
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};

fn frameless(index: i32, style: u32) -> u32 {
    if index == GWL_STYLE.0 {
        // Keep the thick frame for resizing and Snap. WorkerW requires
        // WS_CHILD, which cannot be combined with WS_POPUP.
        let base = style & !WS_CAPTION.0;
        if base & WS_CHILD.0 != 0 {
            base & !WS_POPUP.0
        } else {
            base | WS_POPUP.0
        }
    } else if index == GWL_EXSTYLE.0 {
        style & !(WS_EX_WINDOWEDGE | WS_EX_CLIENTEDGE | WS_EX_STATICEDGE | WS_EX_DLGMODALFRAME).0
    } else {
        style
    }
}

// UXTheme's non-client drawing messages can bypass WM_NCPAINT.
const WM_NCUAHDRAWCAPTION: u32 = 0x00ae;
const WM_NCUAHDRAWFRAME: u32 = 0x00af;

unsafe extern "system" fn guard(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    unsafe {
        if matches!(msg, WM_NCPAINT | WM_NCUAHDRAWCAPTION | WM_NCUAHDRAWFRAME) {
            return LRESULT(0);
        }
        if msg == WM_NCACTIVATE && !IsIconic(hwnd).as_bool() {
            // Tao tracks activation here. Pass it through, asking USER32
            // to update the active state without painting a caption.
            return DefSubclassProc(hwnd, msg, wp, LPARAM(-1));
        }
        if msg == WM_STYLECHANGING && lp.0 != 0 {
            let change = &mut *(lp.0 as *mut STYLESTRUCT);
            change.styleNew = frameless(wp.0 as i32, change.styleNew);
        } else if msg == WM_NCCALCSIZE && !IsZoomed(hwnd).as_bool() {
            // USER32 can synthesize WS_EX_WINDOWEDGE for WS_THICKFRAME.
            // Keep the resize style but give the WebView the full window.
            // Tao still handles the maximized work area and auto-hide taskbar.
            return LRESULT(0);
        } else if msg == WM_NCDESTROY {
            let _ = RemoveWindowSubclass(hwnd, Some(guard), id);
        }
        DefSubclassProc(hwnd, msg, wp, lp)
    }
}

pub fn install(handle: isize) -> std::io::Result<()> {
    // Subclassing must run on the owner thread, before the first ShowWindow.
    if !unsafe { SetWindowSubclass(HWND(handle as _), Some(guard), 1, 0) }.as_bool() {
        return Err(std::io::Error::other(
            "Cannot install the main window frame handler",
        ));
    }
    refresh(handle);
    Ok(())
}

pub fn refresh(handle: isize) {
    let hwnd = HWND(handle as _);
    unsafe {
        for index in [GWL_STYLE, GWL_EXSTYLE] {
            let style = GetWindowLongW(hwnd, index) as u32;
            let next = frameless(index.0, style);
            if next != style {
                SetWindowLongW(hwnd, index, next as i32);
            }
        }
        // Disabling DWM non-client rendering forces the classic USER32
        // frame on some desktops. Leave composition enabled. Windows 10
        // ignores the Win11-only corner and border colour attributes.
        for (attr, value) in [
            (DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND.0 as u32),
            (DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE),
        ] {
            let _ = DwmSetWindowAttribute(
                hwnd,
                attr,
                (&value as *const u32).cast(),
                size_of::<u32>() as u32,
            );
        }
        let _ = SetWindowPos(
            hwnd,
            HWND::default(),
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
        crate::corners::refresh_main(handle);
        let _ = RedrawWindow(
            hwnd,
            None,
            HRGN::default(),
            RDW_INVALIDATE | RDW_NOFRAME | RDW_ALLCHILDREN,
        );
    }
}

#[test]
fn protects_caption_without_removing_resize_or_child_mode() {
    let normal = WS_OVERLAPPEDWINDOW | WS_VISIBLE;
    let restored = frameless(GWL_STYLE.0, normal.0);
    assert_eq!(restored & WS_CAPTION.0, 0);
    assert_eq!(restored & WS_THICKFRAME.0, WS_THICKFRAME.0);
    assert_eq!(frameless(GWL_STYLE.0, restored), restored);
    assert_eq!(
        frameless(GWL_STYLE.0, restored | WS_CHILD.0) & WS_POPUP.0,
        0
    );
    assert_eq!(
        frameless(GWL_EXSTYLE.0, (WS_EX_WINDOWEDGE | WS_EX_APPWINDOW).0),
        WS_EX_APPWINDOW.0
    );
}

#[test]
fn hidden_win32_window_survives_repeated_style_and_source_restores() {
    // Exercise real USER32 messages on Windows runners without requiring a
    // logged-in player, an installed engine, or access to other HWNDs.
    use windows::core::{PCWSTR, w};
    let title: Vec<u16> = "Mineradio-Scene-fixture"
        .encode_utf16()
        .chain([0])
        .collect();
    unsafe {
        let hwnd = CreateWindowExW(
            WS_EX_WINDOWEDGE,
            w!("STATIC"),
            PCWSTR(title.as_ptr()),
            WS_OVERLAPPEDWINDOW,
            0,
            0,
            960,
            540,
            HWND::default(),
            HMENU::default(),
            HINSTANCE::default(),
            None,
        )
        .unwrap();
        install(hwnd.0 as isize).unwrap();
        let mut source = crate::scene_window::Source::new(hwnd, std::process::id(), title);
        for _ in 0..3 {
            SetWindowLongW(hwnd, GWL_STYLE, WS_POPUP.0 as i32);
            SetWindowLongW(hwnd, GWL_STYLE, WS_OVERLAPPEDWINDOW.0 as i32);
            assert_eq!(GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_CAPTION.0, 0);
            SetWindowLongW(
                hwnd,
                GWL_EXSTYLE,
                (WS_EX_WINDOWEDGE | WS_EX_CLIENTEDGE).0 as i32,
            );
            assert_eq!(
                GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_CLIENTEDGE.0,
                0
            );
            SetWindowPos(
                hwnd,
                HWND::default(),
                0,
                0,
                960,
                540,
                SWP_NOZORDER | SWP_NOACTIVATE,
            )
            .unwrap();
            refresh(hwnd.0 as isize);
            let mut outer = RECT::default();
            let mut client = RECT::default();
            GetWindowRect(hwnd, &mut outer).unwrap();
            GetClientRect(hwnd, &mut client).unwrap();
            assert_eq!(client.right, outer.right - outer.left);
            assert_eq!(client.bottom, outer.bottom - outer.top);
            assert_ne!(GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_THICKFRAME.0, 0);
            let region = CreateRectRgn(0, 0, 0, 0);
            assert!(!region.0.is_null());
            assert!(GetWindowRgn(hwnd, region).0 > 1);
            assert!(PtInRegion(region, 480, 270).as_bool());
            for (x, y) in [(0, 0), (959, 0), (0, 539), (959, 539)] {
                assert!(!PtInRegion(region, x, y).as_bool());
            }
            let _ = DeleteObject(region);
            assert_eq!(source.park(), Ok(false));
            assert_eq!(source.park(), Ok(true));
            assert!(!IsWindowVisible(hwnd).as_bool());
        }
        DestroyWindow(hwnd).unwrap();
        assert!(source.park().is_err());
    }
}
