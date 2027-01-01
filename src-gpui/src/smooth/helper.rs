//! The smoothing process (`argus.exe --smooth`): takes its orders from its
//! standard input, and ends when that closes.
use super::{ARGUMENT, held, ripple, taskbar, wheel};
use argus_view_logic::smoothing::{Orders, Taskbar, is_game, may_play};
use std::io::BufRead;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId,
};

/// How often the front window and the taskbar are looked at.
const TICK: Duration = Duration::from_millis(200);
/// The same while the taskbar's colour goes round.
const COLOR_TICK: Duration = Duration::from_millis(66);

pub fn run_mode() -> Option<i32> {
    if !std::env::args().skip(1).any(|arg| arg == ARGUMENT) {
        return None;
    }
    // Places on the screen are in real pixels. Refused when the program's
    // manifest says so already.
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let orders = Arc::new(Mutex::new(Orders::default()));
    let quit = Arc::new(AtomicBool::new(false));
    wheel::start();
    ripple::start();
    let watcher = std::thread::spawn({
        let (orders, quit) = (orders.clone(), quit.clone());
        move || watch(&orders, &quit)
    });
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        // A line this version does not know changes nothing.
        if let Ok(new) = serde_json::from_str::<Orders>(&line) {
            wheel::choose(new.scroll, new.skip.clone(), new.ripple);
            *held(&orders) = new;
            watcher.thread().unpark();
        }
    }
    quit.store(true, Ordering::Release);
    wheel::listen(false);
    watcher.thread().unpark();
    Some(i32::from(watcher.join().is_err()))
}

fn watch(orders: &Mutex<Orders>, quit: &AtomicBool) {
    let mut bar = taskbar::Keeper::new();
    while !quit.load(Ordering::Acquire) {
        let now = held(orders).clone();
        let plays = now.game_runs || playing();
        wheel::listen((now.scroll.is_some() || now.ripple) && !plays);
        // In a game the colour stands still: every change has the desktop
        // drawn anew.
        bar.keep(&now, plays);
        std::thread::park_timeout(if now.taskbar == Taskbar::Colors && !plays {
            COLOR_TICK
        } else {
            TICK
        });
    }
    bar.end();
}

/// Whether the window in front is a game, or fills its screen as one.
fn playing() -> bool {
    let window = unsafe { GetForegroundWindow() };
    if window.is_invalid() || taskbar::is_shell(window) {
        return false;
    }
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    let Some(path) = argus_core::details::image_path_of(pid) else {
        // Not even its name is told: an anti-cheat program hides it, or it
        // runs as administrator. Either way its wheel is not ours.
        return true;
    };
    let name = path.rsplit('\\').next().unwrap_or(&path);
    is_game(&path) || (may_play(name) && fills_screen(window))
}

fn fills_screen(window: HWND) -> bool {
    let mut rect = RECT::default();
    let mut monitor = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let read = unsafe {
        GetWindowRect(window, &mut rect).is_ok()
            && GetMonitorInfoW(
                MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST),
                &mut monitor,
            )
            .as_bool()
    };
    read && rect == monitor.rcMonitor
}
