//! The window without Windows' title bar. Windows still moves, snaps, resizes and closes it: it is only told which part of ours is which.
//! Linux windows carry the desktop's own title bar, so the answer here is simply "off".
#![allow(dead_code)]
#[cfg(windows)]
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
#[cfg(windows)]
use windows::Win32::{
    Foundation::*,
    Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromRect, MonitorFromWindow, ScreenToClient},
    UI::{
        HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi},
        Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON},
        Shell::{ABM_GETAUTOHIDEBAREX, ABM_GETSTATE, ABS_AUTOHIDE, APPBARDATA, SHAppBarMessage},
        WindowsAndMessaging::*,
    },
};

/// The top row, which moves the window wherever nothing else is.
#[cfg(not(windows))]
pub const ROW: f32 = 0.0;
#[cfg(windows)]
pub const ROW: f32 = 64.0;
/// One of the three buttons in the corner.
#[cfg(windows)]
pub const BUTTON: [f32; 2] = [46.0, 36.0];
#[cfg(windows)]
pub const BUTTONS: [(u32, &str); 3] = [(HTMINBUTTON, "Minimize"), (HTMAXBUTTON, "Maximize"), (HTCLOSE, "Close")];
#[cfg(not(windows))]
pub const BUTTON: [f32; 2] = [0.0, 0.0];
#[cfg(not(windows))]
pub const BUTTONS: [(u32, &str); 3] = [(0, "Minimize"), (1, "Maximize"), (2, "Close")];

static ON: AtomicBool = AtomicBool::new(false);
/// The pointer is on a control in the last picture.
static OVER: AtomicBool = AtomicBool::new(false);
static SCALE: AtomicU32 = AtomicU32::new(0);
/// The button that the mouse went down on.
static DOWN: AtomicU32 = AtomicU32::new(0);

#[cfg(windows)]
mod native {

pub fn on() -> bool {
    ON.load(Relaxed)
}
pub fn set(h: HWND, on: bool) {
    ON.store(on, Relaxed);
    let _ = unsafe { SetWindowPos(h, None, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) };
}
/// What was just drawn.
pub fn tell(scale: f32, over: bool) {
    SCALE.store(scale.to_bits(), Relaxed);
    OVER.store(over, Relaxed);
}
pub fn zoomed(h: HWND) -> bool {
    unsafe { IsZoomed(h) }.as_bool()
}
/// The button under the pointer, and whether it is held down.
pub fn pointed(h: HWND) -> (u32, bool) {
    let mut p = POINT::default();
    unsafe {
        if GetCursorPos(&mut p).is_err() || WindowFromPoint(p) != h {
            return (0, false);
        }
        let at = at(h, p);
        (at, at == DOWN.load(Relaxed) && GetAsyncKeyState(VK_LBUTTON.0 as i32) < 0)
    }
}
pub fn press(h: HWND, button: u32) {
    let c = match button {
        HTMINBUTTON => SC_MINIMIZE,
        HTMAXBUTTON if zoomed(h) => SC_RESTORE,
        HTMAXBUTTON => SC_MAXIMIZE,
        _ => SC_CLOSE,
    };
    let _ = unsafe { PostMessageW(Some(h), WM_SYSCOMMAND, WPARAM(c as usize), LPARAM(0)) };
}

/// Which part of the window a point of it is.
fn part(p: [f32; 2], w: f32, scale: f32, edge: f32, over: bool) -> u32 {
    let row = p[1] / scale;
    if p[1] < edge {
        if p[0] < edge { HTTOPLEFT } else if p[0] >= w - edge { HTTOPRIGHT } else { HTTOP }
    } else if row < BUTTON[1] && p[0] >= w - 3.0 * BUTTON[0] * scale {
        BUTTONS[(3.0 - (w - p[0]) / (BUTTON[0] * scale)).clamp(0.0, 2.0) as usize].0
    } else if row < ROW && !over {
        HTCAPTION
    } else {
        HTCLIENT
    }
}
fn at(h: HWND, mut p: POINT) -> u32 {
    let mut r = RECT::default();
    unsafe {
        let _ = ScreenToClient(h, &mut p);
        let _ = GetClientRect(h, &mut r);
    }
    let scale = f32::from_bits(SCALE.load(Relaxed)).max(0.5);
    let edge = if zoomed(h) { 0.0 } else { 5.0 * unsafe { GetDpiForWindow(h) }.max(96) as f32 / 96.0 };
    part([p.x as f32, p.y as f32], r.right as f32, scale, edge, OVER.load(Relaxed))
}

/// Answers what Windows asks about the frame. None leaves it to Windows.
pub fn answer(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
    if !on() {
        return None;
    }
    let point = || POINT { x: (l.0 & 0xffff) as i16 as i32, y: (l.0 >> 16 & 0xffff) as i16 as i32 };
    let button = BUTTONS.iter().any(|b| b.0 as usize == w.0);
    unsafe {
        match m {
            WM_NCCALCSIZE if w.0 != 0 => {
                // The sides stay Windows' own, which keeps the shadow, the round corners and the resizing. Only the top is ours.
                let r = &mut (*(l.0 as *mut NCCALCSIZE_PARAMS)).rgrc[0];
                let top = r.top;
                DefWindowProcW(h, m, w, l);
                r.top = top;
                if GetWindowLongW(h, GWL_STYLE) as u32 & WS_MAXIMIZE.0 != 0 {
                    let dpi = GetDpiForWindow(h);
                    r.top += GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
                    leave_taskbar(h, r);
                }
                Some(LRESULT(0))
            }
            WM_NCHITTEST => {
                let d = DefWindowProcW(h, m, w, l);
                Some(if d.0 as u32 == HTCLIENT { LRESULT(at(h, point()) as isize) } else { d })
            }
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if button => {
                DOWN.store(w.0 as u32, Relaxed);
                Some(LRESULT(0))
            }
            WM_NCLBUTTONUP if button => {
                if DOWN.swap(0, Relaxed) as usize == w.0 {
                    press(h, w.0 as u32);
                }
                Some(LRESULT(0))
            }
            WM_LBUTTONDOWN | WM_NCLBUTTONDOWN => {
                DOWN.store(0, Relaxed);
                None
            }
            WM_NCRBUTTONUP if w.0 as u32 == HTCAPTION => {
                menu(h, point());
                Some(LRESULT(0))
            }
            _ => None,
        }
    }
}
/// The menu that a right click on a title bar opens.
unsafe fn menu(h: HWND, p: POINT) {
    unsafe {
        let m = GetSystemMenu(h, false);
        let big = zoomed(h);
        for (c, can) in [(SC_RESTORE, big), (SC_MOVE, !big), (SC_SIZE, !big), (SC_MINIMIZE, true), (SC_MAXIMIZE, !big)] {
            let _ = EnableMenuItem(m, c, MF_BYCOMMAND | if can { MF_ENABLED } else { MF_GRAYED });
        }
        let c = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, None, h, None);
        if c.0 != 0 {
            let _ = PostMessageW(Some(h), WM_SYSCOMMAND, WPARAM(c.0 as usize), LPARAM(0));
        }
    }
}
/// A taskbar that hides itself only comes back if a maximized window leaves it a line at its edge.
unsafe fn leave_taskbar(h: HWND, r: &mut RECT) {
    unsafe {
        let mut d = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, ..Default::default() };
        if SHAppBarMessage(ABM_GETSTATE, &mut d) as u32 & ABS_AUTOHIDE == 0 {
            return;
        }
        let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut i);
        d.rc = i.rcMonitor;
        // Left, top, right, bottom, as Windows counts them.
        for (edge, side, by) in [(0, &mut r.left, 2), (1, &mut r.top, 2), (2, &mut r.right, -2), (3, &mut r.bottom, -2)] {
            d.uEdge = edge;
            if SHAppBarMessage(ABM_GETAUTOHIDEBAREX, &mut d) != 0 {
                *side += by;
            }
        }
    }
}

/// Where the window was left: left, top, right, bottom, and whether it filled the screen.
pub fn place(h: HWND) -> Option<([i32; 4], bool)> {
    let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    unsafe { GetWindowPlacement(h, &mut p) }.ok()?;
    let r = p.rcNormalPosition;
    // Minimized, it remembers whether it comes back filling the screen.
    let big = p.showCmd == SW_SHOWMAXIMIZED.0 as u32 || p.showCmd == SW_SHOWMINIMIZED.0 as u32 && p.flags.contains(WPF_RESTORETOMAXIMIZED);
    Some(([r.left, r.top, r.right, r.bottom], big))
}
/// Puts the hidden window back there, or as near as today's screens allow.
pub fn put_back(h: HWND, [left, top, right, bottom]: [i32; 4]) {
    unsafe {
        let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(MonitorFromRect(&RECT { left, top, right, bottom }, MONITOR_DEFAULTTONEAREST), &mut i).as_bool() {
            return;
        }
        let w = i.rcWork;
        let [left, top, right, bottom] = fit([left, top, right, bottom], [w.left, w.top, w.right, w.bottom]);
        let p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, showCmd: SW_HIDE.0 as u32, rcNormalPosition: RECT { left, top, right, bottom }, ..Default::default() };
        // On a screen of another scale Windows resizes it on arrival, so the size is set again there.
        for _ in 0..2 {
            let _ = SetWindowPlacement(h, &p);
        }
    }
}
/// Moves, and shrinks if it must, so that all of it is on the screen. The invisible resize border may stick out.
fn fit([l, t, r, b]: [i32; 4], [sl, st, sr, sb]: [i32; 4]) -> [i32; 4] {
    const OUT: i32 = 16;
    let along = |a: i32, z: i32, from: i32, to: i32| {
        let size = (z - a).clamp(200, (to - from + 2 * OUT).max(200));
        let at = a.min(to + OUT - size).max(from - OUT);
        (at, at + size)
    };
    let ((l, r), (t, b)) = (along(l, r, sl, sr), along(t, b, st, sb));
    let t = t.max(st);
    [l, t, r, b]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_top_row_is_a_title_bar() {
        // A window 1000 wide on a screen at 150%.
        let at = |x: f32, y: f32, over| part([x, y], 1000.0, 1.5, 7.5, over);
        assert_eq!([at(2.0, 2.0, false), at(500.0, 2.0, false), at(998.0, 2.0, false)], [HTTOPLEFT, HTTOP, HTTOPRIGHT]);
        assert_eq!([at(800.0, 20.0, false), at(900.0, 20.0, false), at(999.0, 20.0, true)], [HTMINBUTTON, HTMAXBUTTON, HTCLOSE]);
        assert_eq!([at(300.0, 50.0, false), at(300.0, 50.0, true), at(300.0, 97.0, false), at(990.0, 60.0, false)], [HTCAPTION, HTCLIENT, HTCLIENT, HTCAPTION]);
        // Filling the screen, its very corner closes it.
        assert_eq!(part([999.0, 0.0], 1000.0, 1.0, 0.0, false), HTCLOSE);
    }
    #[test]
    fn a_lost_screen_never_hides_the_window() {
        let screen = [0, 0, 1920, 1040];
        assert_eq!(fit([100, 50, 1380, 850], screen), [100, 50, 1380, 850]);
        for from in [[-3000, 200, -1720, 1000], [2500, 1500, 3780, 2300], [0, 0, 5000, 4000], [50, -500, 1330, 300]] {
            let [l, t, r, b] = fit(from, screen);
            assert!(l >= -16 && t >= 0 && r <= 1936 && b <= 1056 && r - l >= 1200 && b - t >= 780, "{from:?}: {l} {t} {r} {b}");
        }
    }
}

}
#[cfg(windows)]
pub use native::*;
#[cfg(not(windows))]
pub fn on() -> bool {
    false
}
#[cfg(not(windows))]
pub fn set(_h: isize, _on: bool) {}
#[cfg(not(windows))]
pub fn tell(_scale: f32, _over: bool) {}
#[cfg(not(windows))]
pub fn zoomed(_h: isize) -> bool {
    false
}
#[cfg(not(windows))]
pub fn pointed(_h: isize) -> (u32, bool) {
    (0, false)
}
#[cfg(not(windows))]
pub fn press(_h: isize, _button: u32) {}
#[cfg(not(windows))]
pub fn answer(_h: isize, _m: u32, _w: usize, _l: isize) -> Option<isize> {
    None
}
#[cfg(not(windows))]
pub fn place(_h: isize) -> Option<([i32; 4], bool)> {
    None
}
#[cfg(not(windows))]
pub fn put_back(_h: isize, _at: [i32; 4]) {}
