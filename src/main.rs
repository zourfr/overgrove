//! Overgrove: a light Minecraft launcher.
#![windows_subsystem = "windows"]
mod access;
mod app;
mod chrome;
mod client;
mod config;
mod desktop;
mod doctor;
mod life;
mod gfx;
mod horizon_mods;
mod lang;
mod lists;
mod math;
mod modrinth;
mod modset;
mod net;
mod packs;
mod party;
mod report;
mod rest;
mod saves;
mod scan;
mod schematic;
mod setup;
mod shared;
mod scene;
mod tex;
mod trophies;
mod ui;
mod update;
mod win;
mod world;

use app::App;
use gfx::Gfx;
use std::{cell::{Cell, RefCell}, path::PathBuf, time::Instant};
use ui::{Key, Ui};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{Direct3D11::*, Dwm::*, Dxgi::Common::*, Dxgi::*, Gdi::{GetDC, GetDeviceCaps, ReleaseDC, ScreenToClient, VREFRESH}},
        System::{Com::{COINIT_APARTMENTTHREADED, CoInitializeEx}, LibraryLoader::{GetModuleHandleW, LOAD_LIBRARY_SEARCH_SYSTEM32, SetDefaultDllDirectories}, Shutdown::ShutdownBlockReasonDestroy},
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, Shell::{DragAcceptFiles, DragFinish, DragQueryFileW, HDROP}, WindowsAndMessaging::*},
    },
    core::*,
};

#[derive(Default)]
struct Input {
    keys: Vec<Key>,
    press: Option<[f32; 2]>,
    release: bool,
    down: bool,
    rpress: Option<[f32; 2]>,
    rrelease: bool,
    rdown: bool,
    wheel: f32,
    /// The pointer moved over the window.
    moved: bool,
    drops: Vec<PathBuf>,
    resized: bool,
    /// The player is moving or resizing the window.
    held: bool,
    closed: bool,
    hand: bool,
    beam: bool,
    asked: Option<desktop::Ask>,
    quit: bool,
}
impl Input {
    /// Whether something waits for an answer on the screen.
    fn waiting(&self) -> bool {
        self.moved || self.resized || self.press.is_some() || self.release || self.down || self.rpress.is_some() || self.rrelease || self.wheel != 0.0 || !self.keys.is_empty() || !self.drops.is_empty()
    }
}
thread_local!(static INPUT: RefCell<Input> = RefCell::new(Input::default()));
type Frame = dyn FnMut() -> Result<bool>;
// Draws one picture. Windows runs a loop of its own while the window is moved or resized, and calls it from there.
thread_local!(static FRAME: Cell<Option<*mut Frame>> = const { Cell::new(None) });
/// True when Overgrove is done. None while a picture is already being drawn.
fn frame() -> Option<Result<bool>> {
    let f = FRAME.take()?;
    let r = unsafe { (*f)() };
    FRAME.set(Some(f));
    Some(r)
}
fn input<T>(f: impl FnOnce(&mut Input) -> T) -> T {
    INPUT.with(|i| f(&mut i.borrow_mut()))
}

extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let at = || [(l.0 & 0xffff) as i16 as f32, (l.0 >> 16 & 0xffff) as i16 as f32];
    if m == WM_MOUSEMOVE || m == WM_NCMOUSEMOVE {
        input(|i| i.moved = true);
    }
    if let Some(r) = chrome::answer(h, m, w, l) {
        return r;
    }
    unsafe {
        match m {
            WM_GETOBJECT => return access::answer(h, w, l).unwrap_or_else(|| DefWindowProcW(h, m, w, l)),
            WM_CLOSE | WM_DESTROY => input(|i| i.closed = true),
            WM_QUERYENDSESSION => {
                desktop::hold_shutdown(h);
                return LRESULT(1);
            }
            // Windows ends us once this is answered, and the server with us, so its world is saved first.
            WM_ENDSESSION if w.0 != 0 => overgrove_core::stop_server(std::time::Duration::from_secs(120)),
            WM_ENDSESSION => drop(ShutdownBlockReasonDestroy(h)),
            WM_SIZE => {
                if input(|i| {
                    i.resized = true;
                    i.held
                }) {
                    frame();
                }
            }
            WM_ENTERSIZEMOVE | WM_EXITSIZEMOVE => {
                let held = m == WM_ENTERSIZEMOVE;
                input(|i| i.held = held);
                if held {
                    SetTimer(Some(h), 1, 10, None);
                } else {
                    let _ = KillTimer(Some(h), 1);
                }
            }
            WM_TIMER if w.0 == 1 => drop(frame()),
            WM_ERASEBKGND => return LRESULT(1),
            WM_COPYDATA => {
                if let Some(a) = desktop::received(h, l) {
                    input(|i| i.asked = Some(a));
                }
                return LRESULT(1);
            }
            WM_LBUTTONDOWN => {
                SetCapture(h);
                input(|i| (i.press, i.down) = (Some(at()), true));
            }
            WM_LBUTTONUP => {
                let _ = ReleaseCapture();
                input(|i| (i.release, i.down) = (true, false));
            }
            WM_RBUTTONDOWN => input(|i| (i.rpress, i.rdown) = (Some(at()), true)),
            WM_RBUTTONUP => input(|i| (i.rrelease, i.rdown) = (true, false)),
            WM_DROPFILES => {
                let drop = HDROP(w.0 as _);
                let count = DragQueryFileW(drop, 0xFFFF_FFFF, None);
                let mut paths = Vec::with_capacity(count as usize);
                for idx in 0..count {
                    let len = DragQueryFileW(drop, idx, None);
                    if len > 0 {
                        let mut buf = vec![0u16; len as usize + 1];
                        DragQueryFileW(drop, idx, Some(&mut buf));
                        paths.push(PathBuf::from(String::from_utf16_lossy(&buf[..len as usize])));
                    }
                }
                DragFinish(drop);
                if !paths.is_empty() {
                    input(|i| i.drops.extend(paths));
                }
            }
            WM_CAPTURECHANGED => input(|i| (i.down, i.rdown) = (false, false)),
            WM_MOUSEWHEEL => input(|i| i.wheel += (w.0 >> 16 & 0xffff) as i16 as f32 / 120.0),
            WM_CHAR => {
                if let Some(c) = char::from_u32(w.0 as u32).filter(|c| !c.is_control()) {
                    input(|i| i.keys.push(Key::Char(c)));
                }
            }
            WM_KEYDOWN => {
                let held = |k: VIRTUAL_KEY| GetKeyState(k.0 as i32) < 0;
                let k = match VIRTUAL_KEY(w.0 as u16) {
                    VK_TAB => Key::Tab(held(VK_SHIFT)),
                    VK_RETURN if held(VK_CONTROL) => Key::Second,
                    VK_RETURN => Key::Enter,
                    VK_ESCAPE => Key::Escape,
                    VK_LEFT => Key::Left,
                    VK_RIGHT => Key::Right,
                    VK_HOME => Key::Home,
                    VK_END => Key::End,
                    VK_BACK => Key::Back,
                    VK_DELETE => Key::Delete,
                    VK_V if held(VK_CONTROL) => Key::Paste,
                    // Held down, the key repeats, and every repeat would close or open the box again.
                    VK_K if held(VK_CONTROL) && l.0 & 1 << 30 != 0 => return LRESULT(0),
                    VK_K if held(VK_CONTROL) => Key::Find,
                    VK_UP => Key::Up,
                    VK_DOWN => Key::Down,
                    _ => return DefWindowProcW(h, m, w, l),
                };
                input(|i| i.keys.push(k));
            }
            WM_SETCURSOR if l.0 as u32 & 0xffff == HTCLIENT => {
                let c = input(|i| if i.hand { IDC_HAND } else if i.beam { IDC_IBEAM } else { IDC_ARROW });
                SetCursor(LoadCursorW(None, c).ok());
                return LRESULT(1);
            }
            WM_GETMINMAXINFO => {
                let s = GetDpiForWindow(h).max(96) as f32 / 96.0;
                (*(l.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: (920.0 * s) as i32, y: (640.0 * s) as i32 };
            }
            WM_DPICHANGED => {
                let r = &*(l.0 as *const RECT);
                let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
            }
            _ => {
                if desktop::tray(h, m, l) {
                    input(|i| i.quit = true);
                }
                return DefWindowProcW(h, m, w, l);
            }
        }
    }
    LRESULT(0)
}

/// When the program began, to see how long opening takes.
static BEGAN: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();

fn main() {
    let _ = BEGAN.set(Instant::now());
    let _ = overgrove_core::BACKUP_PICTURE.set(app::backup_picture);
    // Only Windows' own copies of its libraries, never a file that happens to lie next to us in Downloads.
    let _ = unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) };
    let store = overgrove_core::Store::open();
    let root = store.root.clone();
    if std::env::args().any(|a| a == "--uninstall") {
        return setup::uninstall(&root);
    }
    if std::env::args().any(|a| a == "--install") {
        // The whole installer without its window, for scripts.
        let done = setup::install(true, true).and_then(|_| overgrove_core::client_jar(&root, None, &|_, _| {})).and_then(|jar| tex::extract(&jar, &root.join("textures")));
        std::process::exit(done.is_err() as i32);
    }
    let tried = std::env::var_os("OVERGROVE_SCRIPT").is_some();
    // One Overgrove is enough: a second start brings the first to the front.
    // After an install or update the window before this one may still be closing.
    let again = std::env::args().any(|a| a == "--again");
    let ask = desktop::Ask::from(std::env::args());
    if setup::wanted() && setup::newer_installed() && setup::open_newer() {
        return;
    }
    if !tried && !setup::wanted() {
        if let (false, Ok(w)) = (again, unsafe { FindWindowW(w!("Overgrove"), None) }) {
            return desktop::hand_over(w, ask);
        }
        setup::refresh();
    }
    if let Ok(me) = std::env::current_exe() {
        update::tidy(&me);
    }
    report::watch(&root);
    if let Err(e) = run(ask, store) {
        let s = HSTRING::from(format!("Overgrove could not start its window. Updating your graphics driver usually fixes this.\n\n{e}"));
        unsafe { MessageBoxW(None, &s, w!("Overgrove"), MB_ICONERROR) };
    }
}

fn run(ask: Option<desktop::Ask>, store: overgrove_core::Store) -> Result<()> {
    let mut gpu_accel = store.settings.gpu_acceleration && !store.settings.performance;
    let driver = std::thread::spawn(move || gfx::Device::open(gpu_accel));
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let me = GetModuleHandleW(None)?;
        let class = WNDCLASSW { hInstance: me.into(), lpszClassName: w!("Overgrove"), lpfnWndProc: Some(proc), hIcon: LoadIconW(Some(me.into()), PCWSTR(1 as _))?, ..Default::default() };
        RegisterClassW(&class);
        let s = GetDpiForSystem() as f32 / 96.0;
        let (ww, wh) = ((1280.0 * s).min(GetSystemMetrics(SM_CXSCREEN) as f32 * 0.92) as i32, (800.0 * s).min(GetSystemMetrics(SM_CYSCREEN) as f32 * 0.88) as i32);
        let at = ((GetSystemMetrics(SM_CXSCREEN) - ww) / 2, (GetSystemMetrics(SM_CYSCREEN) - wh) / 2);
        let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), w!("Overgrove"), w!("Overgrove"), WS_OVERLAPPEDWINDOW, at.0, at.1, ww, wh, None, None, Some(me.into()), None)?;
        DragAcceptFiles(hwnd, true);

        let mut app = App::new(hwnd, store, std::env::var_os("OVERGROVE_TEX").filter(|v| !v.is_empty()).map(PathBuf::from));
        if let Some(a) = ask {
            app.asked(a);
        }
        chrome::set(hwnd, app.store.settings.borderless);
        let build = |app: &App, device| -> Result<(Gfx, Ui)> {
            let gfx = Gfx::new(hwnd, app.tex_dir(), device)?;
            let ui = Ui::new(&gfx.dev)?;
            Ok((gfx, ui))
        };
        let mut view = Some(build(&app, driver.join().map_err(|_| Error::from(E_FAIL))??)?);
        // What outlives the graphics: pictures made here, such as a skin being painted, and where everything stood.
        let mut kept = None;
        let keep = |(mut g, mut u): (Gfx, Ui)| (std::mem::take(&mut g.drawn), u.stand());
        let mut script = Script::load();
        if let Some(at) = app.store.settings.window {
            chrome::put_back(hwnd, at);
        }
        let _ = ShowWindow(hwnd, if app.store.settings.maximized || std::env::var_os("OVERGROVE_MAX").is_some() { SW_SHOWMAXIMIZED } else if script.on() { SW_SHOWNOACTIVATE } else { SW_SHOW });
        input(|i| i.resized = true);

        let (mut size, mut asleep, mut ready, mut last) = ((0u32, 0u32), false, app.textures, Instant::now());
        if ready {
            app.scene.paint(true);
        }
        let mut dark = None;
        let mut tidied = Instant::now();
        let start = Instant::now();
        let (mut touched, mut was) = (Instant::now(), [0.0f32; 2]);
        let mut scales = rest::Scales::new();
        let mut was_flat = false;
        // How long the picture on the screen may stand, and whether we were in front when it was drawn.
        let (mut still, mut front) = (None::<f32>, true);
        let mut away: Option<Instant> = None;
        let mut battery = (win::on_battery(), Instant::now());
        let refresh = || { let dc = GetDC(None); let v = GetDeviceCaps(Some(dc), VREFRESH); ReleaseDC(None, dc); v.clamp(30, 360) as f32 };
        let mut hz = refresh();
        let mut draw = || -> Result<bool> {
            // While a game runs, the player may have chosen that closing the window only puts it in the tray.
            if input(|i| i.closed) && app.waits_in_tray() {
                desktop::hide(hwnd);
                input(|i| i.closed = !desktop::away());
            }
            if input(|i| i.closed || i.quit) && !app.may_close(input(|i| i.quit)) {
                input(|i| (i.closed, i.quit) = (false, false));
            }
            if input(|i| i.closed || i.quit) || app.quit || script.done {
                if !script.on() {
                    app.remember_window();
                }
                return Ok(true);
            }
            if let Some(a) = input(|i| i.asked.take()) {
                app.asked(a);
            }
            app.tick();
            if app.store.settings.borderless != chrome::on() {
                chrome::set(hwnd, app.store.settings.borderless);
            }
            if tidied.elapsed().as_secs() >= 10 {
                tidied = Instant::now();
                win::tidy();
            }
            // Behind the game, or minimised: no drawing, and the large buffers go back to Windows.
            let gone = desktop::away() || IsIconic(hwnd).as_bool();
            let hidden = gone || (app.resting() && GetForegroundWindow() != hwnd);
            if hidden {
                if !asleep {
                    asleep = true;
                    if let Some((gfx, _)) = &mut view {
                        gfx.sleep();
                    }
                    win::trim();
                }
                // Out of sight for a moment, all of the graphics go. Behind the game the last picture may still be seen, so they stay.
                if !gone {
                    away = None;
                } else if away.get_or_insert_with(Instant::now).elapsed().as_secs() >= 3 && let Some(v) = view.take() {
                    kept = Some(keep(v));
                    win::tidy();
                    win::trim();
                }
                script.step(&mut app, None);
                MsgWaitForMultipleObjects(None, false, 250, QS_ALLINPUT);
                last = Instant::now();
                return Ok(false);
            }
            away = None;
            // Pages alone are little work, and the graphics card's driver would take more memory than all of Overgrove.
            let flat = app.flat();
            let chip = app.store.settings.gpu_acceleration && !(flat && size.0 * size.1 < 4_200_000);
            if chip != gpu_accel {
                gpu_accel = chip;
                kept = view.take().map(keep);
                win::tidy();
            }
            let again = std::mem::take(&mut asleep) || view.is_none();
            if view.is_none() {
                let mut v = build(&app, gfx::Device::open(gpu_accel)?)?;
                if let Some((drawn, stand)) = kept.take() {
                    v.0.drawn = drawn;
                    v.1.stand_as(stand);
                }
                view = Some(v);
                input(|i| i.resized = true);
            }
            let Some((gfx, ui)) = &mut view else { return Ok(true) };
            // New textures take every island with them, so the player's own has to be put back.
            let textures = std::mem::take(&mut app.new_textures);
            if app.textures && !ready {
                ready = true;
                app.scene.paint(false);
                gfx.reload();
                ui.forget_images();
            } else if textures {
                gfx.reload();
            }
            if flat && !std::mem::replace(&mut was_flat, flat) {
                gfx.sleep();
            }
            let back_again = was_flat && !flat;
            was_flat = flat;
            if again || textures || back_again {
                app.islands_again(gfx);
                still = None;
                touched = Instant::now();
            }
            // Standing still: nothing is drawn until something happens, or a moment has passed.
            let ahead = GetForegroundWindow() == hwnd || script.on();
            let ahead = ahead && !script.behind;
            if let Some(for_) = still && ahead == front && app.scene.calm() && !input(|i| i.waiting()) && !(ahead && app.party_awake()) {
                let left = for_ - last.elapsed().as_secs_f32();
                if left > 0.0 {
                    scales.weigh(touched.elapsed().as_secs_f32());
                    MsgWaitForMultipleObjects(None, false, (left * 1000.0).min(250.0) as u32 + 1, QS_ALLINPUT);
                    return Ok(false);
                }
            }
            if ahead != front || input(|i| i.waiting()) || ahead && app.party_awake() {
                touched = Instant::now();
            }
            front = ahead;
            input(|i| i.moved = false);
            if input(|i| std::mem::take(&mut i.resized)) {
                let mut r = RECT::default();
                GetClientRect(hwnd, &mut r)?;
                size = (r.right.max(1) as u32, r.bottom.max(1) as u32);
                gfx.swap.ResizeBuffers(0, size.0, size.1, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))?;
            }
            let night = app.dark();
            if dark != Some(night) {
                dark = Some(night);
                let v = BOOL::from(night);
                let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &v as *const _ as _, 4);
            }

            // After standing still the world goes on from where it was.
            let dt = if still.is_some() { 0.016 } else { last.elapsed().as_secs_f32().min(0.1) };
            last = Instant::now();
            // Bigger only as far as every page still has the room it was drawn for.
            let dpi = GetDpiForWindow(hwnd) as f32 / 96.0;
            let room = (size.0 as f32 / dpi / 920.0).min(size.1 as f32 / dpi / 640.0).max(1.0);
            let scale = dpi * app.text_size().min(room);
            let mut c = POINT::default();
            let _ = GetCursorPos(&mut c);
            let _ = ScreenToClient(hwnd, &mut c);
            ui.size = [size.0 as f32 / scale, size.1 as f32 / scale];
            ui.mouse = if script.on() { script.at } else { [c.x as f32 / scale, c.y as f32 / scale] };
            ui.dt = dt;
            ui.time = start.elapsed().as_secs_f32();
            let mut drops = Vec::new();
            input(|i| {
                ui.press = i.press.take().map(|p| p.map(|v| v / scale));
                if let Some(p) = ui.press {
                    ui.began = p;
                }
                ui.click = std::mem::take(&mut i.release).then_some(ui.began);
                ui.down = i.down;
                ui.rpress = i.rpress.take().map(|p| p.map(|v| v / scale));
                if let Some(p) = ui.rpress {
                    ui.rbegan = p;
                }
                ui.rclick = std::mem::take(&mut i.rrelease).then_some(ui.rbegan);
                ui.rdown = i.rdown;
                ui.wheel = std::mem::take(&mut i.wheel);
                ui.keys = std::mem::take(&mut i.keys);
                drops = std::mem::take(&mut i.drops);
            });
            if script.on() {
                match std::mem::take(&mut script.finger) {
                    Some(true) => (ui.press, ui.began, script.down) = (Some(script.at), script.at, true),
                    Some(false) => (ui.click, script.down) = (Some(ui.began), false),
                    None => {}
                }
                ui.down = script.down;
            }
            if !drops.is_empty() {
                app.handle_drops(drops, gfx);
            }
            app.scene.size = [size.0 as f32, size.1 as f32];
            if !script.on() {
                app.scene.pointer = [(ui.mouse[0] / ui.size[0] * 2.0 - 1.0).clamp(-1.0, 1.0), (ui.mouse[1] / ui.size[1] * 2.0 - 1.0).clamp(-1.0, 1.0)];
            }
            let (skin, cape) = app.dressed();
            app.scene.step(if still.is_some() && touched.elapsed().as_secs_f32() > 0.4 { 0.0 } else { dt });
            let back: ID3D11Texture2D = gfx.swap.GetBuffer(0)?;
            app.bare = flat || !gfx.warm()?;
            if !app.bare {
                gfx.render(&app.scene, &skin, cape.as_deref(), size, &back)?;
            }
            let wants = access::wants();
            (ui.asked, ui.typed) = (wants.press, wants.typed);
            if wants.focus.is_some() {
                ui.focus = wants.focus;
            }
            ui.begin(&back, scale)?;
            app.draw(ui, gfx);
            chrome::tell(scale, ui.over);
            ui.end()?;
            access::publish(&ui.nodes, ui.focus, app.said(), scale);
            input(|i| (i.hand, i.beam) = (ui.hand, ui.beam));
            script.step(&mut app, Some((gfx, &back)));
            app.photo_save(gfx, size, &skin, cape.as_deref());
            while let Some(to) = app.card_to.take() {
                let ok = card(&app, ui, gfx, &to).is_ok();
                app.card_done(&to, ok);
            }
            drop(back);
            // Full speed while something answers the player, then slower, then not at all. See rest.rs.
            if ui.moving || !app.scene.calm() || (front && ui.mouse != was) || ui.down || (front && app.telling()) {
                touched = Instant::now();
            }
            was = ui.mouse;
            if battery.1.elapsed().as_secs() >= 5 {
                battery = (win::on_battery(), Instant::now());
                hz = refresh();
            }
            let idle = touched.elapsed().as_secs_f32() + if touched.elapsed().as_secs_f32() < 0.4 { 0.0 } else { script.idle };
            let rate = rest::pace(rest::Now { flat, front, battery: battery.0 || script.battery, motion: app.scene.motion, idle }, hz);
            // A blinking cursor needs a few pictures a second in front. A screen reader needs quick answers.
            still = if rate.is_some() || script.on() && script.finger.is_some() || access::on() || app.bare && !flat { None } else if front && (ui.typing || !flat) { Some(0.25) } else { Some(1.0) };
            let rate = rate.unwrap_or(30.0);
            if (app.scene.calm() || app.scene.loading.is_some()) && (flat || !app.bare) {
                scales.weigh(touched.elapsed().as_secs_f32());
            }
            let every = (hz / rate).round().clamp(1.0, 4.0) as u32;
            // The screen can only be told to wait four of its own pictures.
            let left = 1.0 / rate - last.elapsed().as_secs_f32() - 4.0 / hz;
            if hz / rate > 4.5 && left > 0.0 {
                MsgWaitForMultipleObjects(None, false, (left * 1000.0) as u32, QS_ALLINPUT);
            }
            let r = gfx.swap.Present(every, DXGI_PRESENT(0));
            if r == DXGI_ERROR_DEVICE_REMOVED || r == DXGI_ERROR_DEVICE_RESET {
                // The graphics driver restarted (an update, a crash).
                // The next turn builds everything again.
                kept = view.take().map(keep);
            } else if r == DXGI_STATUS_OCCLUDED {
                std::thread::sleep(std::time::Duration::from_millis(if script.on() { 16 } else { 100 }));
            }
            Ok(false)
        };
        let draw: *mut (dyn FnMut() -> Result<bool> + '_) = &mut draw;
        // Taken back below, before anything it borrows is gone.
        FRAME.set(Some(std::mem::transmute::<*mut (dyn FnMut() -> Result<bool> + '_), *mut Frame>(draw)));
        let end = loop {
            let mut m = MSG::default();
            // A screen reader asks hundreds of small questions, each waiting for the last answer: stay a moment for them.
            let until = Instant::now() + std::time::Duration::from_millis(if access::on() { 8 } else { 0 });
            loop {
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
                if Instant::now() >= until {
                    break;
                }
                MsgWaitForMultipleObjectsEx(None, 1, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            }
            match frame() {
                Some(Ok(false)) | None => {}
                Some(r) => break r.map(|_| ()),
            }
        };
        FRAME.set(None);
        desktop::tidy(hwnd);
        access::close(hwnd);
        // Only still running if something went wrong with the window: its world is saved all the same.
        overgrove_core::stop_server(std::time::Duration::from_secs(120));
        end
    }
}

/// For testing: OVERGROVE_SCRIPT holds steps split by ";", such as "wait 2; shot home.png; skins; wait 1; quit".
struct Script {
    steps: std::collections::VecDeque<String>,
    until: Instant,
    /// Pretended, to see how Overgrove rests.
    behind: bool,
    battery: bool,
    idle: f32,
    /// The pointer, a press or release still to come, and whether it is held.
    at: [f32; 2],
    finger: Option<bool>,
    down: bool,
    /// Pictures drawn since the last weighing, when the last one was, and the longest wait between two in ms.
    drawn: (u32, Instant, f32),
    any: bool,
    done: bool,
}
impl Script {
    fn load() -> Script {
        let s = std::env::var("OVERGROVE_SCRIPT").unwrap_or_default();
        let steps: std::collections::VecDeque<String> = s.split(';').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
        Script { any: !steps.is_empty(), steps, until: Instant::now(), behind: false, battery: false, idle: 0.0, at: [-9.0; 2], finger: None, down: false, drawn: (0, Instant::now(), 0.0), done: false }
    }
    fn on(&self) -> bool {
        self.any
    }
    fn step(&mut self, app: &mut App, view: Option<(&Gfx, &ID3D11Texture2D)>) {
        if view.is_some() {
            self.drawn = (self.drawn.0 + 1, Instant::now(), self.drawn.2.max(self.drawn.1.elapsed().as_secs_f32() * 1000.0));
        }
        if !self.any || Instant::now() < self.until {
            return;
        }
        let Some(s) = self.steps.pop_front() else { return };
        match s.split_once(' ').unwrap_or((&s, "")) {
            ("wait", t) => self.until = Instant::now() + std::time::Duration::from_secs_f32(t.parse().unwrap_or(1.0)),
            ("shot", p) => {
                if let Some((g, t)) = view {
                    if let Err(e) = shot(g, t, p) {
                        let _ = std::fs::write(format!("{p}.error.txt"), e.to_string());
                    }
                }
            }
            ("size", v) => {
                let n: Vec<i32> = v.split('x').filter_map(|n| n.parse().ok()).collect();
                if let ([w, h], Ok(win)) = (&n[..], unsafe { FindWindowW(w!("Overgrove"), None) }) {
                    let _ = unsafe { SetWindowPos(win, None, 0, 0, *w, *h, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE) };
                }
            }
            ("behind", v) => self.behind = v != "off",
            ("battery", v) => self.battery = v != "off",
            ("at", v) => {
                if let [x, y] = v.split(',').filter_map(|n| n.parse().ok()).collect::<Vec<f32>>()[..] {
                    self.at = [x, y];
                }
            }
            ("press" | "release", _) => self.finger = Some(s == "press"),
            ("photo", v) => app.photo_script(v),
            ("wheel", v) => input(|i| i.wheel += v.parse().unwrap_or(0.0)),
            ("type", v) => input(|i| i.keys.extend(v.chars().map(Key::Char))),
            ("find", _) => input(|i| i.keys.push(Key::Find)),
            ("enter", _) => input(|i| i.keys.push(Key::Enter)),
            ("left", _) => input(|i| i.keys.push(Key::Left)),
            ("right", _) => input(|i| i.keys.push(Key::Right)),
            ("esc", _) => input(|i| i.keys.push(Key::Escape)),
            ("rub", v) => input(|i| i.keys.extend((0..v.parse().unwrap_or(1)).map(|_| Key::Back))),
            ("idle", v) => self.idle = v.parse().unwrap_or(0.0),
            ("min" | "back", _) => {
                if let Ok(w) = unsafe { FindWindowW(w!("Overgrove"), None) } {
                    let _ = unsafe { ShowWindow(w, if s == "min" { SW_MINIMIZE } else { SW_RESTORE }) };
                }
            }
            ("weigh", v) => {
                use std::io::Write;
                if let Some(f) = std::env::var_os("OVERGROVE_WEIGH").and_then(|p| std::fs::OpenOptions::new().create(true).append(true).open(p).ok()) {
                    let _ = writeln!(&f, "{v:34} {:6.1} MB  {:4} pictures, longest wait {:4.0} ms, {:5} ms since the start", win::footprint(), self.drawn.0, self.drawn.2, BEGAN.get().map_or(0, |b| b.elapsed().as_millis()));
                }
                self.drawn = (0, Instant::now(), 0.0);
            }
            ("quit", _) => self.done = true,
            _ => app.script(&s),
        }
    }
}
/// Draws the recap again on its own, large enough to share.
fn card(app: &App, ui: &mut Ui, g: &Gfx, to: &std::path::Path) -> Result<()> {
    const K: f32 = 2.5;
    let [w, h] = app::recap::CARD;
    let d = D3D11_TEXTURE2D_DESC { Width: (w * K) as u32, Height: (h * K) as u32, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32, ..Default::default() };
    let mut t = None;
    unsafe { g.dev.CreateTexture2D(&d, None, Some(&mut t))? };
    let t = t.unwrap();
    ui.begin(&t, K)?;
    app.draw_card(ui, g, ui::r(0.0, 0.0, w, h), 0.0);
    ui.end()?;
    shot(g, &t, &to.to_string_lossy())
}
fn shot(g: &Gfx, t: &ID3D11Texture2D, path: &str) -> Result<()> {
    unsafe {
        let mut d = D3D11_TEXTURE2D_DESC::default();
        t.GetDesc(&mut d);
        (d.Usage, d.BindFlags, d.CPUAccessFlags, d.MiscFlags) = (D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ.0 as u32, 0);
        let mut s = None;
        g.dev.CreateTexture2D(&d, None, Some(&mut s))?;
        let s = s.unwrap();
        g.ctx.CopyResource(&s, t);
        let mut m = D3D11_MAPPED_SUBRESOURCE::default();
        g.ctx.Map(&s, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
        let mut px = Vec::with_capacity((d.Width * d.Height * 3) as usize);
        for y in 0..d.Height {
            let row = std::slice::from_raw_parts((m.pData as *const u8).add((y * m.RowPitch) as usize), d.Width as usize * 4);
            px.extend(row.chunks(4).flat_map(|p| [p[2], p[1], p[0]]));
        }
        g.ctx.Unmap(&s, 0);
        {
            let f = std::fs::File::create(path)?;
            let mut e = png::Encoder::new(std::io::BufWriter::new(f), d.Width, d.Height);
            e.set_color(png::ColorType::Rgb);
            if let Ok(mut w) = e.write_header() {
                let _ = w.write_image_data(&px);
            }
        }
        Ok(())
    }
}
