//! The gliding wheel. A low-level hook takes each notch of a plain wheel and
//! a thread gives it back in small turns, one for each frame, which Windows
//! hands to the window under the pointer as it does any wheel.
//!
//! Left alone: turns with Ctrl, Shift, Alt or the Windows key held (zoom and
//! the like), wheels and touchpads finer than a notch, turns another program
//! made, the taskbar, programs that run as administrator when this one does
//! not (they would take no turn from it), games and the programs the user
//! chose.
use super::{held, ripple, taskbar};
use argus_view_logic::smoothing::{Glide, Level, NOTCH, is_game};
use std::collections::{BTreeSet, HashMap};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Condvar, LazyLock, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{GetDC, GetDeviceCaps, ReleaseDC, VREFRESH};
use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows::Win32::System::Threading::{
    GetCurrentThread, GetCurrentThreadId, OpenProcess, OpenProcessToken,
    PROCESS_QUERY_LIMITED_INFORMATION, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_WHEEL, MOUSEINPUT, SendInput,
    VIRTUAL_KEY, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GA_ROOT, GetAncestor, GetCursorPos, GetMessageW, GetWindowThreadProcessId,
    HC_ACTION, HHOOK, LLMHF_INJECTED, MSG, MSLLHOOKSTRUCT, PM_NOREMOVE, PeekMessageW,
    PostThreadMessageW, SetWindowsHookExW, UnhookWindowsHookEx, WH_MOUSE_LL, WM_APP,
    WM_LBUTTONDOWN, WM_MOUSEWHEEL, WindowFromPoint,
};

/// Marks the turns this thread makes.
const OURS: usize = 0x5669_6554;
/// To the hook's thread: listen (1) or not (0).
const LISTEN: u32 = WM_APP + 1;
/// How long what was found out about a window holds.
const REMEMBER: Duration = Duration::from_secs(20);

struct Turn {
    glide: Glide,
    /// The top-level window it is for (`HWND`).
    window: isize,
}

#[derive(Default)]
struct Choice {
    level: Level,
    skip: BTreeSet<String>,
}

static TURN: LazyLock<Mutex<Turn>> = LazyLock::new(|| {
    Mutex::new(Turn {
        glide: Glide::default(),
        window: 0,
    })
});
static TURNED: Condvar = Condvar::new();
static CHOICE: LazyLock<Mutex<Choice>> = LazyLock::new(Default::default);
/// For each top-level window, whether its wheel is left alone.
static LEFT_ALONE: LazyLock<Mutex<HashMap<isize, (Instant, bool)>>> =
    LazyLock::new(Default::default);
static THREAD: AtomicU32 = AtomicU32::new(0);
static LISTENING: AtomicBool = AtomicBool::new(false);
/// What of the mouse is wanted, while it is listened to.
static GLIDES: AtomicBool = AtomicBool::new(false);
static RIPPLES: AtomicBool = AtomicBool::new(false);
/// A test turns the wheel with `SendInput`, which is otherwise left alone.
static TAKES_INJECTED: AtomicBool = AtomicBool::new(false);

/// Starts the two threads; nothing is listened to yet.
pub fn start() {
    let (ready, started) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut message = MSG::default();
        unsafe {
            // Gives the thread its queue before anything is posted to it.
            let _ = PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE);
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
            THREAD.store(GetCurrentThreadId(), Ordering::Release);
        }
        let _ = ready.send(());
        hook_loop();
    });
    let _ = started.recv();
    std::thread::spawn(|| {
        let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL) };
        glide_loop();
    });
}

pub fn choose(level: Option<Level>, skip: BTreeSet<String>, ripples: bool) {
    GLIDES.store(level.is_some(), Ordering::Release);
    RIPPLES.store(ripples, Ordering::Release);
    if level.is_none() {
        held(&TURN).glide.stop();
    }
    *held(&CHOICE) = Choice {
        level: level.unwrap_or_default(),
        skip,
    };
    held(&LEFT_ALONE).clear();
}

/// Listens to the mouse, or takes the hook away altogether.
pub fn listen(on: bool) {
    if LISTENING.swap(on, Ordering::AcqRel) != on {
        let thread = THREAD.load(Ordering::Acquire);
        let _ = unsafe { PostThreadMessageW(thread, LISTEN, WPARAM(usize::from(on)), LPARAM(0)) };
        if !on {
            held(&TURN).glide.stop();
        }
    }
}

fn hook_loop() {
    let mut hook: Option<HHOOK> = None;
    let mut message = MSG::default();
    while unsafe { GetMessageW(&mut message, None, 0, 0) }.0 > 0 {
        if message.message != LISTEN {
            continue;
        }
        if message.wParam.0 == 0 {
            if let Some(hook) = hook.take() {
                let _ = unsafe { UnhookWindowsHookEx(hook) };
            }
        } else if hook.is_none() {
            hook = unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(on_mouse), None, 0) }.ok();
        }
    }
}

/// Runs for every move of the mouse: whatever is not a turn goes on at once.
unsafe extern "system" fn on_mouse(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let event = || unsafe { &*(data.0 as *const MSLLHOOKSTRUCT) };
        match message.0 as u32 {
            WM_MOUSEWHEEL if GLIDES.load(Ordering::Acquire) && take(event()) => {
                return LRESULT(1);
            }
            WM_LBUTTONDOWN if RIPPLES.load(Ordering::Acquire) => ripple::click(event().pt),
            _ => {}
        }
    }
    unsafe { CallNextHookEx(None, code, message, data) }
}

/// Whether the turn is taken to be given back bit by bit.
fn take(turn: &MSLLHOOKSTRUCT) -> bool {
    if turn.dwExtraInfo == OURS
        || (turn.flags & LLMHF_INJECTED != 0 && !TAKES_INJECTED.load(Ordering::Relaxed))
    {
        return false;
    }
    let delta = i32::from((turn.mouseData >> 16) as u16 as i16);
    if delta == 0 || delta % NOTCH != 0 || key_held() {
        return false;
    }
    let Some(window) = window_at(turn.pt) else {
        return false;
    };
    if left_alone(window) {
        return false;
    }
    let level = held(&CHOICE).level;
    let mut state = held(&TURN);
    if state.window != window.0 as isize {
        state.glide.stop();
        state.window = window.0 as isize;
    }
    state.glide.turn(delta, level);
    drop(state);
    TURNED.notify_one();
    true
}

fn key_held() -> bool {
    [VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN]
        .into_iter()
        .any(|VIRTUAL_KEY(key)| unsafe { GetAsyncKeyState(i32::from(key)) } < 0)
}

/// The top-level window at `point`.
fn window_at(point: POINT) -> Option<HWND> {
    let window = unsafe { WindowFromPoint(point) };
    if window.is_invalid() {
        return None;
    }
    let root = unsafe { GetAncestor(window, GA_ROOT) };
    Some(if root.is_invalid() { window } else { root })
}

fn left_alone(window: HWND) -> bool {
    let key = window.0 as isize;
    let mut known = held(&LEFT_ALONE);
    if let Some((at, alone)) = known.get(&key)
        && at.elapsed() < REMEMBER
    {
        return *alone;
    }
    let alone = look_up(window);
    if known.len() > 256 {
        known.clear();
    }
    known.insert(key, (Instant::now(), alone));
    alone
}

fn look_up(window: HWND) -> bool {
    if taskbar::is_shell(window) {
        return true;
    }
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    let Some(path) = argus_core::details::image_path_of(pid) else {
        return true;
    };
    let name = path.rsplit('\\').next().unwrap_or(&path).to_lowercase();
    is_game(&path) || held(&CHOICE).skip.contains(&name) || !takes_input(pid)
}

/// Whether the process takes input this one sends: not when it runs as
/// administrator and this one does not.
fn takes_input(pid: u32) -> bool {
    if argus_core::privilege::is_elevated() {
        return true;
    }
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return false;
        };
        let mut token = HANDLE::default();
        let opened = OpenProcessToken(process, TOKEN_QUERY, &mut token).is_ok();
        let _ = CloseHandle(process);
        if !opened {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION::default();
        let mut length = 0;
        let told = GetTokenInformation(
            token,
            TokenElevation,
            Some((&raw mut elevation).cast()),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut length,
        )
        .is_ok();
        let _ = CloseHandle(token);
        told && elevation.TokenIsElevated == 0
    }
}

fn glide_loop() -> ! {
    let mut last: Option<Instant> = None;
    let mut frame = Duration::from_millis(7);
    loop {
        let mut state = held(&TURN);
        if state.glide.idle() {
            last = None;
            state = TURNED
                .wait_while(state, |state| state.glide.idle())
                .unwrap_or_else(|broken| broken.into_inner());
            frame = frame_time();
        }
        let now = Instant::now();
        let passed = last.map_or(frame, |last| now - last);
        last = Some(now);
        // The pointer left the window: what is left would scroll another.
        let mut at = POINT::default();
        let over = unsafe { GetCursorPos(&mut at) }.is_ok()
            && window_at(at).is_some_and(|window| window.0 as isize == state.window);
        if !over {
            state.glide.stop();
            continue;
        }
        let part = state.glide.frame(passed.as_secs_f64().min(0.05));
        drop(state);
        if part != 0 && !give(part) {
            held(&TURN).glide.stop();
            continue;
        }
        std::thread::sleep(frame);
    }
}

fn give(part: i32) -> bool {
    let input = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                mouseData: part as u32,
                dwFlags: MOUSEEVENTF_WHEEL,
                dwExtraInfo: OURS,
                ..Default::default()
            },
        },
    };
    unsafe { SendInput(&[input], size_of::<INPUT>() as i32) == 1 }
}

/// How long the display shows a frame.
fn frame_time() -> Duration {
    let rate = unsafe {
        let screen = GetDC(None);
        let rate = GetDeviceCaps(Some(screen), VREFRESH);
        ReleaseDC(None, screen);
        rate
    };
    Duration::from_secs_f64(1. / f64::from(rate.clamp(60, 240)))
}

#[cfg(test)]
mod tests {
    use super::{TAKES_INJECTED, choose, listen, start};
    use argus_view_logic::smoothing::{Level, NOTCH};
    use std::collections::BTreeSet;
    use std::sync::Mutex;
    use std::sync::atomic::Ordering;
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_WHEEL, MOUSEINPUT, SendInput,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE,
        PeekMessageW, RegisterClassW, SetCursorPos, SetForegroundWindow, WM_MOUSEWHEEL, WNDCLASSW,
        WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
    };
    use windows::core::w;

    static GOT: Mutex<Vec<i32>> = Mutex::new(Vec::new());

    unsafe extern "system" fn procedure(
        window: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if message == WM_MOUSEWHEEL {
            let delta = i32::from((wparam.0 >> 16) as u16 as i16);
            GOT.lock().unwrap().push(delta);
            return LRESULT(0);
        }
        unsafe { DefWindowProcW(window, message, wparam, lparam) }
    }

    fn pump(time: Duration) {
        let until = Instant::now() + time;
        let mut message = MSG::default();
        while Instant::now() < until {
            while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
                unsafe { DispatchMessageW(&message) };
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn turn(delta: i32) {
        let input = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    mouseData: delta as u32,
                    dwFlags: MOUSEEVENTF_WHEEL,
                    ..Default::default()
                },
            },
        };
        assert_eq!(unsafe { SendInput(&[input], size_of::<INPUT>() as i32) }, 1);
    }

    /// With the real hook, on a desktop of one's own: it moves the pointer
    /// and turns the wheel. Run by the build, not with the other tests.
    #[test]
    #[ignore = "moves the pointer and turns the wheel"]
    fn a_notch_arrives_whole_in_many_small_turns() {
        let window = unsafe {
            let class = WNDCLASSW {
                lpfnWndProc: Some(procedure),
                hInstance: GetModuleHandleW(None).unwrap().into(),
                lpszClassName: w!("VieTaskWheelTest"),
                ..Default::default()
            };
            assert_ne!(RegisterClassW(&class), 0);
            CreateWindowExW(
                WS_EX_TOPMOST,
                w!("VieTaskWheelTest"),
                w!("VieTask"),
                WS_POPUP | WS_VISIBLE,
                100,
                100,
                300,
                300,
                None,
                None,
                Some(class.hInstance),
                None,
            )
            .unwrap()
        };
        unsafe {
            let _ = SetForegroundWindow(window);
            SetCursorPos(200, 200).unwrap();
        }
        TAKES_INJECTED.store(true, Ordering::Relaxed);
        start();
        pump(Duration::from_millis(300));

        // Not listened to: as the wheel turned it.
        turn(-NOTCH);
        pump(Duration::from_millis(500));
        assert_eq!(*GOT.lock().unwrap(), [-NOTCH]);

        choose(Some(Level::Medium), BTreeSet::new(), false);
        listen(true);
        pump(Duration::from_millis(300));
        GOT.lock().unwrap().clear();
        turn(-NOTCH);
        turn(-NOTCH);
        pump(Duration::from_millis(1500));
        let got = std::mem::take(&mut *GOT.lock().unwrap());
        println!("{got:?}");
        assert_eq!(got.iter().sum::<i32>(), -2 * NOTCH);
        assert!(got.len() > 10);

        // Left alone for a program the user chose: this one.
        let name = std::env::current_exe().unwrap();
        let name = name.file_name().unwrap().to_str().unwrap().to_lowercase();
        choose(Some(Level::Medium), [name].into(), false);
        turn(NOTCH);
        pump(Duration::from_millis(500));
        assert_eq!(std::mem::take(&mut *GOT.lock().unwrap()), [NOTCH]);

        // And no longer listened to.
        choose(Some(Level::Medium), BTreeSet::new(), false);
        listen(false);
        pump(Duration::from_millis(300));
        turn(NOTCH);
        pump(Duration::from_millis(500));
        assert_eq!(*GOT.lock().unwrap(), [NOTCH]);
        unsafe { DestroyWindow(window) }.unwrap();
    }
}
