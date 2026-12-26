use crate::Event;
use std::{cell::Cell, ptr::null_mut, sync::OnceLock};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{LibraryLoader::GetModuleHandleW, Threading::CreateMutexW},
        UI::{Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
    core::w,
};

use crate::shortcut::Shortcut;
use std::sync::atomic::{AtomicI32, Ordering};
static PANEL_HWND: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static ACTIVE: AtomicI32 = AtomicI32::new(0);
use crate::recorder::{Recorder, Update};
use std::sync::Mutex;
static RECORDING: Mutex<Option<(usize, Recorder)>> = Mutex::new(None);
pub fn record(hwnd: HWND) {
    *RECORDING.lock().unwrap() = Some((hwnd as usize, Recorder::default()));
}
pub fn record_app(hwnd: HWND) {
    *RECORDING.lock().unwrap() = Some((hwnd as usize, Recorder::app()));
}
pub fn stop_recording() {
    *RECORDING.lock().unwrap() = None;
}
fn capture(key: u16, down: bool) -> bool {
    let Ok(mut session) = RECORDING.try_lock() else {
        return false;
    };
    let Some((hwnd, recorder)) = session.as_mut() else {
        return false;
    };
    if !foreground(*hwnd as HWND) {
        *session = None;
        send(Event::Recorded(Update::Cancel));
        return false;
    }
    if !down && !recorder.holds(key) {
        return false;
    }
    if let Some(update) = recorder.step(key, down) {
        if !matches!(update, Update::Preview(_)) {
            *session = None
        }
        send(Event::Recorded(update));
    }
    true
}
static HIDDEN: AtomicI32 = AtomicI32::new(0);
pub fn hidden() -> Option<Shortcut> {
    Shortcut::decode(HIDDEN.load(Ordering::Acquire)).filter(|k| k.key != 0)
}
pub fn restore_hidden(hwnd: HWND, previous: Option<Shortcut>) {
    if let Some(key) = previous {
        let _ = change_hidden(hwnd, key);
    } else if let Some(k) = hidden() {
        unsafe {
            UnregisterHotKey(hwnd, k.id());
        }
        HIDDEN.store(0, Ordering::Release);
    }
}
pub fn change_hidden(hwnd: HWND, next: Shortcut) -> Result<(), &'static str> {
    if !next.valid() || next.key == 0 || next == active() {
        return Err("Choose a different Hidden shortcut.");
    }
    let old = hidden();
    if old == Some(next) {
        return Ok(());
    }
    unsafe {
        if RegisterHotKey(hwnd, next.id(), next.mods | MOD_NOREPEAT, next.key.into()) == 0 {
            return Err("Hidden shortcut unavailable. Choose another.");
        }
        if let Some(old) = old {
            UnregisterHotKey(hwnd, old.id());
        }
    }
    HIDDEN.store(next.id(), Ordering::Release);
    Ok(())
}
pub fn active() -> Shortcut {
    Shortcut::decode(ACTIVE.load(Ordering::Acquire)).unwrap_or_default()
}
pub fn quit() {
    send(Event::Quit)
}
pub fn change(hwnd: HWND, next: Shortcut, save: bool) -> Result<(), &'static str> {
    if !next.valid() {
        return Err("Use Ctrl, Alt or Win with a letter, digit or Space.");
    }
    let old = active();
    let changed = next != old;
    unsafe {
        // Reserve the new combination before giving up the working one.
        if changed
            && next.key != 0
            && RegisterHotKey(hwnd, next.id(), next.mods | MOD_NOREPEAT, next.key.into()) == 0
        {
            return Err("That shortcut is unavailable. Try another combination.");
        }
        if save && next.save().is_err() {
            if changed && next.key != 0 {
                UnregisterHotKey(hwnd, next.id());
            }
            return Err("Couldn’t save your shortcut. Check folder permissions.");
        }
        if changed && old.key != 0 {
            UnregisterHotKey(hwnd, old.id());
        }
    }
    ACTIVE.store(next.id(), Ordering::Release);
    tray(hwnd, NIM_MODIFY);
    Ok(())
}

static EVENTS: OnceLock<async_channel::Sender<Event>> = OnceLock::new();
static RESTART: OnceLock<u32> = OnceLock::new();
const TRAY: u32 = WM_APP + 43;
pub(crate) fn send(event: Event) {
    if let Some(tx) = EVENTS.get() {
        let _ = tx.try_send(event);
    }
}
pub fn single() -> bool {
    // Windows releases the named mutex handle when this process exits.
    unsafe {
        !CreateMutexW(null_mut(), 0, w!("Local\\GPUI.Launcher.0.1")).is_null()
            && GetLastError() != ERROR_ALREADY_EXISTS
    }
}
pub fn error() {
    unsafe {
        MessageBoxW(
            null_mut(),
            w!("Could not start the LauncheR window, tray icon or Windows key hook."),
            w!("LauncheR"),
            MB_ICONERROR,
        );
    }
}
// Shell handlers can pump messages. Never run one inside a GPUI update:
// an icon completion can otherwise re-enter the mutably borrowed app.
pub fn open(target: String) -> async_channel::Receiver<bool> {
    let (tx, rx) = async_channel::bounded(1);
    // A failed spawn closes the channel, reported as a launch failure.
    let _ = std::thread::Builder::new()
        .name("shell-launch".into())
        .spawn(move || {
            let _ = tx.try_send(open_on_worker(&target));
        });
    rx
}

fn open_on_worker(target: &str) -> bool {
    use windows_sys::Win32::System::Com::*;
    let path: Vec<_> = target.encode_utf16().chain([0]).collect();
    unsafe {
        if CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED as u32) < 0 {
            return false;
        }
        // Finish shell dispatch before this short-lived STA exits.
        let mut info = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
            lpVerb: w!("open"),
            lpFile: path.as_ptr(),
            nShow: SW_SHOWNORMAL,
            ..Default::default()
        };
        let ok = ShellExecuteExW(&mut info) != 0;
        CoUninitialize();
        ok
    }
}

#[test]
fn missing_shortcut_reports_failure_from_shell_worker() {
    let path = std::env::temp_dir().join(format!("missing-launch-{}.lnk", std::process::id()));
    assert!(!path.exists());
    let result = open(path.to_string_lossy().into_owned());
    assert_eq!(result.recv_blocking(), Ok(false));
    assert!(result.recv_blocking().is_err());
}

#[derive(Default, Copy, Clone)]
struct Tap {
    held: u8,
    candidate: bool,
}
impl Tap {
    fn step(&mut self, key: u32, down: bool, modified: bool) -> (bool, bool) {
        let bit = match key as u16 {
            VK_LWIN => 1,
            VK_RWIN => 2,
            _ => {
                self.candidate = false;
                return (false, false);
            }
        };
        if down {
            if self.held & bit != 0 {
                return (false, false);
            }
            self.candidate = self.held == 0 && !modified;
            self.held |= bit;
            (self.candidate, false)
        } else {
            let toggle = self.candidate && self.held == bit;
            self.held &= !bit;
            self.candidate = false;
            (false, toggle)
        }
    }
}
thread_local! {static TAP:Cell<Tap>=Cell::new(Tap::default());}
const REPLAY: usize = 0x45112;
unsafe extern "system" fn keyboard(code: i32, w: usize, l: isize) -> isize {
    unsafe {
        if code == HC_ACTION as i32 {
            let data = &*(l as *const KBDLLHOOKSTRUCT);
            if data.dwExtraInfo != REPLAY && capture(data.vkCode as u16, data.flags & LLKHF_UP == 0)
            {
                return 1;
            }
            if data.dwExtraInfo != REPLAY
                && data.flags & LLKHF_INJECTED == 0
                && crate::chords::process(data.vkCode as u16, data.flags & LLKHF_UP == 0, REPLAY)
            {
                return 1;
            }
            if ACTIVE.load(Ordering::Acquire) != 0
                && TAP.get().held == 0
                && !foreground(PANEL_HWND.load(Ordering::Acquire) as HWND)
            {
                return CallNextHookEx(null_mut(), code, w, l);
            }
            if data.dwExtraInfo != REPLAY {
                let key = data.vkCode;
                let down = data.flags & LLKHF_UP == 0;
                let win = matches!(key as u16, VK_LWIN | VK_RWIN);
                let modified = down
                    && win
                    && [VK_SHIFT, VK_CONTROL, VK_MENU]
                        .iter()
                        .any(|k| GetAsyncKeyState(*k as i32) < 0);
                let mut tap = TAP.get();
                let pending = tap.candidate;
                let held = tap.held;
                let (hold, toggle) = tap.step(key, down, modified);
                TAP.set(tap);
                if toggle {
                    send(Event::Toggle);
                    return 1;
                }
                if hold || (pending && tap.candidate) {
                    return 1;
                }
                if pending {
                    // Resolve a chord by restoring the deferred Win down immediately
                    // before its companion key. The physical Win up passes through.
                    let win_key = if held == 1 { VK_LWIN } else { VK_RWIN };
                    let mut keys = [INPUT::default(); 2];
                    keys[0].r#type = INPUT_KEYBOARD;
                    keys[0].Anonymous.ki = KEYBDINPUT {
                        wVk: win_key,
                        dwFlags: KEYEVENTF_EXTENDEDKEY,
                        dwExtraInfo: REPLAY,
                        ..Default::default()
                    };
                    keys[1].r#type = INPUT_KEYBOARD;
                    keys[1].Anonymous.ki = KEYBDINPUT {
                        wVk: key as u16,
                        wScan: data.scanCode as u16,
                        dwFlags: if data.flags & LLKHF_EXTENDED != 0 {
                            KEYEVENTF_EXTENDEDKEY
                        } else {
                            0
                        },
                        dwExtraInfo: REPLAY,
                        ..Default::default()
                    };
                    let count = if down { 2 } else { 1 };
                    if SendInput(count, keys.as_ptr(), size_of::<INPUT>() as i32) == 2 {
                        return 1;
                    }
                }
            }
        }
        CallNextHookEx(null_mut(), code, w, l)
    }
}
fn tray(hwnd: HWND, action: u32) -> bool {
    unsafe {
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_ICON | NIF_TIP | NIF_MESSAGE,
            uCallbackMessage: TRAY,
            hIcon: LoadIconW(GetModuleHandleW(null_mut()), 1 as *const u16),
            ..Default::default()
        };
        for (c, v) in data
            .szTip
            .iter_mut()
            .zip(format!("LauncheR • {} to search", active().label()).encode_utf16())
        {
            *c = v
        }
        Shell_NotifyIconW(action, &data) != 0
    }
}
unsafe extern "system" fn subclass(
    hwnd: HWND,
    msg: u32,
    w: usize,
    l: isize,
    _: usize,
    _: usize,
) -> isize {
    unsafe {
        if Some(&msg) == RESTART.get() {
            tray(hwnd, NIM_ADD);
        }
        if msg == WM_HOTKEY && hidden().is_some_and(|k| k.id() == w as i32) {
            send(Event::Hidden);
            return 0;
        }
        if msg == WM_HOTKEY && w as i32 == active().id() && w != 0 {
            send(Event::Toggle);
            return 0;
        }
        if msg == WM_CLOSE {
            hide(hwnd);
            return 0;
        }
        if msg == TRAY {
            match l as u32 {
                WM_LBUTTONUP => send(Event::Toggle),
                WM_RBUTTONUP => {
                    let menu = CreatePopupMenu();
                    AppendMenuW(menu, MF_STRING, 1, w!("Options"));
                    AppendMenuW(menu, MF_STRING, 2, w!("Quit"));
                    let mut p = POINT::default();
                    GetCursorPos(&mut p);
                    SetForegroundWindow(hwnd);
                    let choice = TrackPopupMenu(
                        menu,
                        TPM_RETURNCMD | TPM_RIGHTBUTTON,
                        p.x,
                        p.y,
                        0,
                        hwnd,
                        null_mut(),
                    );
                    DestroyMenu(menu);
                    PostMessageW(hwnd, WM_NULL, 0, 0);
                    match choice {
                        1 => send(Event::Options),
                        2 => quit(),
                        _ => {}
                    }
                }
                _ => {}
            }
            return 0;
        }
        DefSubclassProc(hwnd, msg, w, l)
    }
}

pub fn set_events(tx: async_channel::Sender<Event>) {
    let _ = EVENTS.set(tx);
}
pub fn install(hwnd: HWND) -> bool {
    PANEL_HWND.store(hwnd as usize, Ordering::Release);
    hide(hwnd);
    unsafe {
        let _ = RESTART.set(RegisterWindowMessageW(w!("TaskbarCreated")));
        SetWindowTextW(hwnd, w!("LauncheR"));
        let icon = LoadIconW(GetModuleHandleW(null_mut()), 1 as *const u16);
        for size in [ICON_SMALL, ICON_BIG] {
            SendMessageW(hwnd, WM_SETICON, size as usize, icon as isize);
        }
        if SetWindowSubclass(hwnd, Some(subclass), 1, 0) == 0 || !tray(hwnd, NIM_ADD) {
            return false;
        }
        // Dedicated message pump keeps the hook independent of rendering and indexing.
        std::thread::spawn(|| {
            std::thread::spawn(taskbar::watch);
            let mouse = SetWindowsHookExW(
                WH_MOUSE_LL,
                Some(taskbar::mouse),
                GetModuleHandleW(null_mut()),
                0,
            );
            let hook = SetWindowsHookExW(
                WH_KEYBOARD_LL,
                Some(keyboard),
                GetModuleHandleW(null_mut()),
                0,
            );
            if hook.is_null() || mouse.is_null() {
                send(Event::Failed);
                return;
            }
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            UnhookWindowsHookEx(mouse);
            UnhookWindowsHookEx(hook);
        });
    }
    true
}
pub fn remove(hwnd: HWND) {
    PANEL_HWND.store(0, Ordering::Release);
    if let Some(k) = hidden() {
        unsafe {
            UnregisterHotKey(hwnd, k.id());
        }
        HIDDEN.store(0, Ordering::Release);
    }
    if active().key != 0 {
        unsafe {
            UnregisterHotKey(hwnd, active().id());
        }
    }
    tray(hwnd, NIM_DELETE);
}
pub fn visible(hwnd: HWND) -> bool {
    unsafe { IsWindowVisible(hwnd) != 0 }
}
pub fn hide(hwnd: HWND) {
    stop_recording();
    unsafe {
        ShowWindow(hwnd, SW_HIDE);
    }
}
pub const WIDTH: i32 = 640;
pub const HEADER: i32 = 60;
pub const FOOTER: i32 = 34;
pub const ROW: i32 = 34;
pub const PAD: i32 = 8;
const TOP: i32 = 1 + HEADER + PAD;
const BOTTOM: i32 = 1 + FOOTER + PAD;
pub const HEIGHT: i32 = TOP + BOTTOM + ROW * crate::search::LIMIT as i32;
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Panel {
    Search(usize),
    Shutdown,
    Options,
}

// The first native frame can restore the old maximum-height rectangle.
// Keep the latest logical panel request, not the opening row count, so
// typing or switching panels before that frame cannot be undone.
#[derive(Clone, Copy, Default)]
struct Opening {
    generation: u64,
    panel: Option<Panel>,
    radius: i32,
}
impl Opening {
    fn begin(&mut self, panel: Panel, radius: i32) -> u64 {
        self.generation = self.generation.wrapping_add(1);
        self.panel = Some(panel);
        self.radius = radius;
        self.generation
    }
    fn search_rows(&mut self, rows: usize, radius: i32) {
        if matches!(self.panel, Some(Panel::Search(_))) {
            self.panel = Some(Panel::Search(rows));
            self.radius = radius;
        }
    }
    fn current(self, generation: u64) -> Option<(Panel, i32)> {
        if self.generation == generation {
            self.panel.map(|panel| (panel, self.radius))
        } else {
            None
        }
    }
}
thread_local! {
    static OPENING: Cell<Opening> = Cell::new(Opening::default());
}

pub fn search_height(rows: usize) -> i32 {
    TOP + BOTTOM + ROW * rows.clamp(1, 26) as i32
}
fn centered_panel(r: RECT, dpi: u32, panel: Panel) -> (i32, i32, i32, i32) {
    let scale = |v: i32| (v * dpi as i32 + 48) / 96;
    let available = (r.bottom - r.top - 16).max(1);
    let (width, full_height, height, anchor) = match panel {
        Panel::Shutdown => (410, 176, 176, 88),

        Panel::Options => (530, 334, 334, 167),
        Panel::Search(n) => (
            WIDTH,
            HEIGHT.max(search_height(n)),
            search_height(n),
            TOP + ROW * n.clamp(10, 26) as i32 / 2,
        ),
    };
    let w = scale(width).min((r.right - r.left - 16).max(1));
    let full = scale(full_height).min(available);
    let y = (r.top + (r.bottom - r.top) / 2 - scale(anchor))
        .clamp(r.top + 8, (r.bottom - full - 8).max(r.top + 8));
    (
        r.left + (r.right - r.left - w) / 2,
        y,
        w,
        scale(height).min(full),
    )
}

unsafe fn clip_panel(hwnd: HWND, w: i32, h: i32, dpi: u32, radius: i32) {
    unsafe {
        // Deliver the final client size after GPUI releases the active window update.
        PostMessageW(
            hwnd,
            WM_SIZE,
            SIZE_RESTORED as usize,
            ((h << 16) | w) as isize,
        );
        // Let DWM antialias the full panel on Windows 11. Older versions use a region.
        #[link(name = "dwmapi")]
        unsafe extern "system" {
            fn DwmSetWindowAttribute(hwnd: HWND, attr: u32, value: *const u32, len: u32) -> i32;
        }
        let preference = if radius == 0 { 1 } else { 2 };
        if DwmSetWindowAttribute(hwnd, 33, &preference, 4) == 0 {
            return;
        }
        if radius == 0 {
            SetWindowRgn(hwnd, null_mut(), 1);
            return;
        }
        let d = (2 * radius * dpi as i32 + 48) / 96;
        let region = CreateRoundRectRgn(0, 0, w + 1, h + 1, d, d);
        if !region.is_null() && SetWindowRgn(hwnd, region, 1) == 0 {
            DeleteObject(region);
        }
    }
}
pub fn update_corners(hwnd: HWND, radius: i32) {
    OPENING.with(|state| {
        let mut opening = state.get();
        opening.radius = radius;
        state.set(opening);
    });
    unsafe {
        let mut r = RECT::default();
        if GetClientRect(hwnd, &mut r) != 0 {
            clip_panel(
                hwnd,
                r.right,
                r.bottom,
                windows_sys::Win32::UI::HiDpi::GetDpiForWindow(hwnd),
                radius,
            );
        }
    }
}
pub fn resize_results(hwnd: HWND, rows: usize, radius: i32) {
    OPENING.with(|state| {
        let mut opening = state.get();
        opening.search_rows(rows, radius);
        state.set(opening);
    });
    unsafe {
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut info) == 0 {
            return;
        }
        let dpi = windows_sys::Win32::UI::HiDpi::GetDpiForWindow(hwnd);
        let (x, y, w, h) = centered_panel(info.rcMonitor, dpi, Panel::Search(rows));
        let mut r = RECT::default();
        if GetWindowRect(hwnd, &mut r) != 0 && (r.right - r.left, r.bottom - r.top) != (w, h) {
            if SetWindowPos(hwnd, null_mut(), x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE) != 0 {
                clip_panel(hwnd, w, h, dpi, radius);
            }
        }
    }
}

fn notice_rect(work: RECT, dpi: u32) -> (i32, i32, i32, i32) {
    let scale = |v: i32| (v * dpi as i32 + 48) / 96;
    let gap = scale(16);
    let w = scale(362).min((work.right - work.left - gap * 2).max(1));
    let h = scale(88);
    (work.right - gap - w, work.bottom - gap - h, w, h)
}

// GPUI normally activates popups on mouse down. Keep a settings draft focused
// until the notification's click handler decides whether to open Updates.
unsafe extern "system" fn notice_proc(
    hwnd: HWND,
    msg: u32,
    w: usize,
    l: isize,
    _: usize,
    _: usize,
) -> isize {
    if msg == WM_MOUSEACTIVATE {
        return MA_NOACTIVATE as isize;
    }
    unsafe { DefSubclassProc(hwnd, msg, w, l) }
}

pub fn show_notice(hwnd: HWND, radius: i32) -> bool {
    unsafe {
        let mut cursor = POINT::default();
        GetCursorPos(&mut cursor);
        let monitor = MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(monitor, &mut info) == 0 {
            return false;
        }
        let (mut dpi, mut dy) = (96, 96);
        if windows_sys::Win32::UI::HiDpi::GetDpiForMonitor(monitor, 0, &mut dpi, &mut dy) < 0 {
            dpi = 96;
        }
        let (x, y, w, h) = notice_rect(info.rcWork, dpi);
        SetWindowSubclass(hwnd, Some(notice_proc), 1, 0);
        SetWindowLongW(hwnd, GWL_STYLE, WS_POPUP as i32);
        let style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        SetWindowLongW(
            hwnd,
            GWL_EXSTYLE,
            ((style & !WS_EX_APPWINDOW) | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE) as i32,
        );
        if SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            x,
            y,
            w,
            h,
            SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_FRAMECHANGED,
        ) == 0
        {
            return false;
        }
        clip_panel(hwnd, w, h, dpi, radius);
        true
    }
}

fn first_frame_needs_resize(actual: (i32, i32), expected: (i32, i32)) -> bool {
    actual != expected
}

pub fn show_panel(hwnd: HWND, window: &mut gpui::Window, panel: Panel, radius: i32) {
    unsafe {
        let mut cursor = POINT::default();
        if GetCursorPos(&mut cursor) == 0 {
            cursor = POINT::default()
        }
        let monitor = MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(monitor, &mut info) == 0 {
            return;
        }
        let (mut dpi, mut dy) = (96, 96);
        if windows_sys::Win32::UI::HiDpi::GetDpiForMonitor(monitor, 0, &mut dpi, &mut dy) < 0 {
            dpi = 96
        }
        let monitor_rect = info.rcMonitor;
        let generation = OPENING.with(|state| {
            let mut opening = state.get();
            let generation = opening.begin(panel, radius);
            state.set(opening);
            generation
        });
        let (x, y, w, h) = centered_panel(monitor_rect, dpi, panel);
        SetWindowLongW(hwnd, GWL_STYLE, WS_POPUP as i32);
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            x,
            y,
            w,
            h,
            SWP_SHOWWINDOW | SWP_FRAMECHANGED | SWP_NOACTIVATE,
        );
        clip_panel(hwnd, w, h, dpi, radius);
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
        SetFocus(hwnd);
        if !foreground(hwnd) {
            window.activate_window()
        }
        // First activation and cross-monitor DPI changes can restore a different
        // rectangle. Reuse the opening coordinates even if the pointer has moved.
        let correct_bounds = move || {
            let Some((panel, radius)) = OPENING.with(|state| state.get().current(generation))
            else {
                return;
            };
            let mut r = RECT::default();
            if visible(hwnd) && GetWindowRect(hwnd, &mut r) != 0 {
                let (x, y, w, h) = centered_panel(monitor_rect, dpi, panel);
                let resized =
                    first_frame_needs_resize((r.right - r.left, r.bottom - r.top), (w, h));
                if resized || (r.left, r.top) != (x, y) {
                    let flags = SWP_NOACTIVATE | if resized { 0 } else { SWP_NOSIZE };
                    if SetWindowPos(hwnd, HWND_TOPMOST, x, y, w, h, flags) != 0 && resized {
                        clip_panel(hwnd, w, h, dpi, radius);
                    }
                }
            }
        };
        window.on_next_frame(move |window, _| {
            correct_bounds();
            // The first inactive frame can reapply the initial search bounds.
            window.on_next_frame(move |_, _| correct_bounds());
        });
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn first_frame_corrects_stale_full_search_height() {
        let expected = (WIDTH, search_height(4));
        assert!(first_frame_needs_resize((WIDTH, HEIGHT), expected));
        assert!(!first_frame_needs_resize(expected, expected));
    }
    #[test]
    fn first_frame_uses_latest_search_rows_and_ignores_old_openings() {
        let mut opening = Opening::default();
        let initial = opening.begin(Panel::Search(4), 12);
        opening.search_rows(10, 12);
        let (panel, _) = opening.current(initial).unwrap();
        assert_eq!(panel, Panel::Search(10));
        assert!(!first_frame_needs_resize(
            (WIDTH, HEIGHT),
            (WIDTH, search_height(10))
        ));
        opening.search_rows(2, 8);
        assert_eq!(opening.current(initial), Some((Panel::Search(2), 8)));
        let next = opening.begin(Panel::Options, 8);
        opening.search_rows(7, 0);
        assert_eq!(opening.current(initial), None);
        assert_eq!(opening.current(next), Some((Panel::Options, 8)));
    }

    #[test]
    fn notice_stays_inside_scaled_work_area() {
        let work = RECT {
            left: -1920,
            top: -200,
            right: 0,
            bottom: 820,
        };
        assert_eq!(notice_rect(work, 144), (-567, 664, 543, 132));
    }
    use super::*;
    #[test]
    fn cursor_monitor_coordinates() {
        let left = RECT {
            left: -1920,
            top: 0,
            right: 0,
            bottom: 1080,
        };
        let full = centered_panel(left, 96, Panel::Search(10));
        assert_eq!(full, (-1280, 301, 640, 452));
        assert_eq!(full.1 + TOP + 5 * ROW, 540);
        assert_eq!(
            centered_panel(left, 96, Panel::Search(3)),
            (-1280, 301, 640, 214)
        );
        assert_eq!(
            centered_panel(left, 96, Panel::Options),
            (-1225, 373, 530, 334)
        );
        let above = RECT {
            left: 1920,
            top: -1440,
            right: 4480,
            bottom: 0,
        };
        assert_eq!(
            centered_panel(above, 144, Panel::Search(10)),
            (2720, -1079, 960, 678)
        );
    }
    #[test]
    fn win_chords() {
        let mut t = Tap::default();
        for key in [VK_LWIN as u32, VK_RWIN as u32] {
            assert_eq!(t.step(key, true, false), (true, false));
            assert_eq!(t.step(key, true, false), (false, false));
            assert!(t.step(key, false, false).1);
            t.step(key, true, false);
            t.step(69, true, false);
            assert!(!t.step(key, false, false).1);
            assert_eq!(t.step(key, true, true), (false, false));
            assert!(!t.step(key, false, false).1);
        }
    }
}

pub fn foreground(hwnd: HWND) -> bool {
    unsafe { GetForegroundWindow() == hwnd }
}
// Query Explorer away from the mouse hook. If Windows doesn't expose a Start
// button, leave that taskbar untouched.
mod taskbar {
    use super::*;
    use std::{sync::Mutex, time::Duration};
    use windows::Win32::{Foundation, System::Com::*, UI::Accessibility::*};
    type Button = (usize, Foundation::RECT);
    static BUTTONS: Mutex<Vec<Button>> = Mutex::new(Vec::new());
    thread_local! {static PRESSED:Cell<bool>=const{Cell::new(false)};}
    fn locate(uia: &IUIAutomation) -> windows::core::Result<Vec<Button>> {
        let mut buttons = vec![];
        unsafe {
            let filter =
                uia.CreatePropertyCondition(UIA_AutomationIdPropertyId, &"StartButton".into())?;
            for class in [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")] {
                let mut bar = null_mut();
                loop {
                    bar = FindWindowExW(null_mut(), bar, class, null_mut());
                    if bar.is_null() {
                        break;
                    }
                    if let Ok(root) = uia.ElementFromHandle(Foundation::HWND(bar))
                        && let Ok(start) = root.FindFirst(TreeScope_Descendants, &filter)
                        && let Ok(rect) = start.CurrentBoundingRectangle()
                        && rect.right > rect.left
                        && rect.bottom > rect.top
                    {
                        buttons.push((bar as usize, rect));
                    }
                }
            }
        }
        Ok(buttons)
    }
    fn automation() -> windows::core::Result<IUIAutomation> {
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
        }
    }
    pub(super) fn watch() {
        let Ok(uia) = automation() else { return };
        loop {
            let buttons = locate(&uia).unwrap_or_default();
            if let Ok(mut cache) = BUTTONS.lock() {
                *cache = buttons
            }
            std::thread::sleep(Duration::from_secs(5));
        }
    }
    fn hit(p: POINT) -> bool {
        let Ok(cache) = BUTTONS.try_lock() else {
            return false;
        };
        cache.iter().any(|(bar, r)| {
            p.x >= r.left
                && p.x < r.right
                && p.y >= r.top
                && p.y < r.bottom
                && unsafe { GetAncestor(WindowFromPoint(p), GA_ROOT) as usize == *bar }
        })
    }
    pub(super) unsafe extern "system" fn mouse(code: i32, w: usize, l: isize) -> isize {
        unsafe {
            if code == HC_ACTION as i32 {
                match w as u32 {
                    WM_LBUTTONDOWN if hit((*(l as *const MSLLHOOKSTRUCT)).pt) => {
                        PRESSED.set(true);
                        return 1;
                    }
                    WM_LBUTTONUP if PRESSED.replace(false) => {
                        if hit((*(l as *const MSLLHOOKSTRUCT)).pt) {
                            send(Event::Toggle)
                        }
                        return 1;
                    }
                    _ => {}
                }
            }
            CallNextHookEx(null_mut(), code, w, l)
        }
    }
    #[test]
    #[ignore]
    fn local_taskbar() {
        let uia = automation().unwrap();
        let buttons = locate(&uia).unwrap();
        assert!(!buttons.is_empty());
        let r = buttons[0].1;
        *BUTTONS.lock().unwrap() = buttons;
        assert!(hit(POINT {
            x: (r.left + r.right) / 2,
            y: (r.top + r.bottom) / 2
        }));
        assert!(!hit(POINT {
            x: r.right + 10,
            y: r.top
        }));
    }
}
