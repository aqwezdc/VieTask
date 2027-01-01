//! The Windows 10 taskbar: its background, and its buttons in the middle.
//!
//! Nothing is put into Explorer. The background is set as other programs set
//! it (`SetWindowCompositionAttribute`, which Windows does not document), and
//! the list of buttons (`MSTaskListWClass`) is moved within its own place.
//! Explorer draws both anew now and then, so they are looked at again and
//! again. Windows 11 draws its taskbar in another way: there nothing is done.
use argus_view_logic::smoothing::{Orders, Taskbar, centred, round_color};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromWindow};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationCacheRequest, IUIAutomationCondition,
    TreeScope_Children, UIA_BoundingRectanglePropertyId,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowExW, FindWindowW, GetClassNameW, GetForegroundWindow, GetWindowRect,
    IsIconic, IsWindowVisible, IsZoomed, SMTO_ABORTIFHUNG, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE,
    SWP_NOSENDCHANGING, SWP_NOSIZE, SWP_NOZORDER, SendMessageTimeoutW, SetWindowPos,
    WM_DWMCOMPOSITIONCHANGED,
};
use windows::core::{BOOL, PCWSTR, s, w};

/// How often the buttons are measured while nothing seems to happen.
const MEASURE: Duration = Duration::from_millis(600);
/// How long the buttons take to slide to a new place.
const SLIDE: Duration = Duration::from_millis(280);

/// Whether this Windows draws its taskbar the way this knows.
pub fn supported() -> bool {
    crate::shell::os_build().is_some_and(|build| build < 22000)
}

/// Whether the window is the taskbar or a part of it.
pub fn is_shell(window: HWND) -> bool {
    let mut class = [0u16; 64];
    let length = unsafe { GetClassNameW(window, &mut class) }.max(0) as usize;
    matches!(
        String::from_utf16_lossy(&class[..length]).as_str(),
        "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "NotifyIconOverflowWindow"
            | "Progman"
            | "WorkerW"
    )
}

/// Every display's taskbar, the main one first.
fn bars() -> Vec<HWND> {
    let mut bars: Vec<HWND> = unsafe { FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) }
        .ok()
        .into_iter()
        .collect();
    let mut after = None;
    while let Ok(bar) =
        unsafe { FindWindowExW(None, after, w!("Shell_SecondaryTrayWnd"), PCWSTR::null()) }
    {
        bars.push(bar);
        after = Some(bar);
        if bars.len() > 16 {
            break;
        }
    }
    bars
}

/// The main taskbar's list of buttons, and the place it lies in.
fn buttons() -> Option<(HWND, HWND)> {
    unsafe {
        let bar = FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()).ok()?;
        let strip = FindWindowExW(Some(bar), None, w!("ReBarWindow32"), PCWSTR::null()).ok()?;
        let place = FindWindowExW(Some(strip), None, w!("MSTaskSwWClass"), PCWSTR::null()).ok()?;
        let list = FindWindowExW(Some(place), None, w!("MSTaskListWClass"), PCWSTR::null()).ok()?;
        Some((place, list))
    }
}

fn rect(window: HWND) -> Option<RECT> {
    let mut rect = RECT::default();
    unsafe { GetWindowRect(window, &mut rect) }.ok()?;
    Some(rect)
}

#[repr(C)]
struct Accent {
    state: u32,
    flags: u32,
    /// Alpha, blue, green, red.
    color: u32,
    animation: u32,
}

#[repr(C)]
struct Attribute {
    kind: u32,
    data: *mut Accent,
    size: usize,
}

const ACCENT_POLICY: u32 = 19;
const ACCENT_DISABLED: u32 = 0;
const ACCENT_TRANSPARENT: u32 = 2;
const ACCENT_ACRYLIC: u32 = 4;

fn paint(bar: HWND, state: u32, color: u32) {
    type Set = unsafe extern "system" fn(HWND, *mut Attribute) -> BOOL;
    static SET: std::sync::OnceLock<Option<Set>> = std::sync::OnceLock::new();
    let Some(set) = SET.get_or_init(|| unsafe {
        let user32 = GetModuleHandleW(w!("user32.dll")).ok()?;
        let found = GetProcAddress(user32, s!("SetWindowCompositionAttribute"))?;
        Some(std::mem::transmute::<
            unsafe extern "system" fn() -> isize,
            Set,
        >(found))
    }) else {
        return;
    };
    let mut accent = Accent {
        state,
        flags: 2,
        color,
        animation: 0,
    };
    let mut attribute = Attribute {
        kind: ACCENT_POLICY,
        data: &mut accent,
        size: size_of::<Accent>(),
    };
    let _ = unsafe { set(bar, &mut attribute) };
}

/// Whether Windows draws its taskbar light, with dark text on it.
pub fn light() -> bool {
    let (mut value, mut size) = (0u32, size_of::<u32>() as u32);
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("SystemUsesLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut value).cast()),
            Some(&mut size),
        )
    };
    read.is_ok() && value != 0
}

fn monitor(window: HWND) -> isize {
    unsafe { MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST) }.0 as isize
}

/// The displays a maximized window fills.
fn covered() -> Vec<isize> {
    unsafe extern "system" fn look(window: HWND, found: LPARAM) -> BOOL {
        let found = unsafe { &mut *(found.0 as *mut Vec<isize>) };
        unsafe {
            if IsZoomed(window).as_bool()
                && IsWindowVisible(window).as_bool()
                && !IsIconic(window).as_bool()
            {
                // Apps from the Store leave windows behind that are not shown.
                let mut cloaked = 0u32;
                let _ = DwmGetWindowAttribute(
                    window,
                    DWMWA_CLOAKED,
                    (&raw mut cloaked).cast(),
                    size_of::<u32>() as u32,
                );
                if cloaked == 0 {
                    found.push(monitor(window));
                }
            }
        }
        true.into()
    }
    let mut found: Vec<isize> = Vec::new();
    let _ = unsafe { EnumWindows(Some(look), LPARAM(&raw mut found as isize)) };
    found
}

/// Puts the background and the buttons back as Windows has them.
pub fn restore() {
    if !supported() {
        return;
    }
    for bar in bars() {
        unpaint(bar);
    }
    if let Some((_, list)) = buttons() {
        move_to(list, 0);
    }
}

fn unpaint(bar: HWND) {
    paint(bar, ACCENT_DISABLED, 0);
    // Explorer sets its own background again when told that the desktop's
    // composition changed.
    unsafe {
        SendMessageTimeoutW(
            bar,
            WM_DWMCOMPOSITIONCHANGED,
            WPARAM(1),
            LPARAM(0),
            SMTO_ABORTIFHUNG,
            500,
            None,
        );
    }
}

/// Moves the list of buttons along its place; it keeps its size.
fn move_to(list: HWND, x: i32) {
    unsafe {
        let _ = SetWindowPos(
            list,
            None,
            x,
            0,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOSENDCHANGING | SWP_ASYNCWINDOWPOS,
        );
    }
}

/// Reads how much of its list the buttons take.
struct Ruler {
    automation: IUIAutomation,
    all: IUIAutomationCondition,
    request: IUIAutomationCacheRequest,
}

impl Ruler {
    fn new() -> windows::core::Result<Self> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let automation: IUIAutomation =
                CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
            let all = automation.CreateTrueCondition()?;
            let request = automation.CreateCacheRequest()?;
            request.AddProperty(UIA_BoundingRectanglePropertyId)?;
            Ok(Self {
                automation,
                all,
                request,
            })
        }
    }

    /// The pixels from the first button's start to the last one's end.
    fn measure(&self, list: HWND) -> Option<i32> {
        unsafe {
            let found = self
                .automation
                .ElementFromHandle(list)
                .and_then(|list| {
                    list.FindAllBuildCache(TreeScope_Children, &self.all, &self.request)
                })
                .ok()?;
            let (mut start, mut end) = (i32::MAX, i32::MIN);
            for index in 0..found.Length().ok()? {
                let Ok(rect) = found
                    .GetElement(index)
                    .and_then(|button| button.CachedBoundingRectangle())
                else {
                    continue;
                };
                if rect.right > rect.left && rect.bottom > rect.top {
                    start = start.min(rect.left);
                    end = end.max(rect.right);
                }
            }
            (end > start).then_some(end - start)
        }
    }
}

/// Keeps the taskbar as chosen.
pub struct Keeper {
    look: Taskbar,
    centre: bool,
    ruler: Option<Ruler>,
    /// What the list was asked to lie at, and how wide its buttons were.
    at: i32,
    width: i32,
    measured: Option<Instant>,
    front: isize,
    /// Since when the colour goes round, and the last one painted.
    begun: Instant,
    color: [u8; 3],
}

impl Keeper {
    pub fn new() -> Self {
        Self {
            look: Taskbar::Own,
            centre: false,
            ruler: None,
            at: 0,
            width: 0,
            measured: None,
            front: 0,
            begun: Instant::now(),
            color: round_color(0.),
        }
    }

    /// `still`: a game is played, and the colour stands still.
    pub fn keep(&mut self, orders: &Orders, still: bool) {
        let (look, centre) = (orders.taskbar, orders.centre);
        if !supported() {
            return;
        }
        if look == Taskbar::Own {
            if self.look != Taskbar::Own {
                bars().into_iter().for_each(unpaint);
            }
        } else {
            if look == Taskbar::Colors && !still {
                self.color = round_color(self.begun.elapsed().as_secs_f64());
            }
            let light = light();
            let covered = if orders.dim { covered() } else { Vec::new() };
            for bar in bars() {
                let under = covered.contains(&monitor(bar));
                let (state, color) = match (look, light) {
                    (_, true) if under => (ACCENT_ACRYLIC, 0xB3FF_FFFF),
                    (_, false) if under => (ACCENT_ACRYLIC, 0xB300_0000),
                    (Taskbar::Glass, true) => (ACCENT_ACRYLIC, 0x66FF_FFFF),
                    (Taskbar::Glass, false) => (ACCENT_ACRYLIC, 0x6600_0000),
                    (Taskbar::Colors, _) => {
                        let [red, green, blue] = self.color.map(u32::from);
                        let color = 0x8000_0000 | blue << 16 | green << 8 | red;
                        (ACCENT_TRANSPARENT, color)
                    }
                    _ => (ACCENT_TRANSPARENT, 0),
                };
                paint(bar, state, color);
            }
        }
        self.look = look;
        if centre {
            self.centre_buttons();
        } else if self.centre {
            self.slide(0);
        }
        self.centre = centre;
    }

    /// Everything back, before the process ends.
    pub fn end(&mut self) {
        if self.look != Taskbar::Own || self.centre {
            restore();
        }
    }

    fn centre_buttons(&mut self) {
        let Some((place, list)) = buttons() else {
            return;
        };
        let bar = unsafe { FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) }.ok();
        let (Some(bar), Some(room), Some(now)) = (bar.and_then(rect), rect(place), rect(list))
        else {
            return;
        };
        // On a side of the display the buttons are stacked: left alone.
        if bar.right - bar.left < bar.bottom - bar.top {
            return;
        }
        // A program opened, closed or came forward: the buttons may have
        // changed.
        let front = unsafe { GetForegroundWindow() }.0 as isize;
        let due = self.measured.is_none_or(|at| at.elapsed() >= MEASURE) || front != self.front;
        self.front = front;
        if due {
            self.measured = Some(Instant::now());
            if self.ruler.is_none() {
                self.ruler = Ruler::new().ok();
            }
            match self.ruler.as_ref().and_then(|ruler| ruler.measure(list)) {
                Some(width) => self.width = width,
                // Explorer does not answer, or has no button: as it is.
                None => return,
            }
        }
        if self.width == 0 {
            return;
        }
        let target = centred(
            bar.left,
            bar.right - bar.left,
            room.left,
            room.right - room.left,
            self.width,
        );
        let lies = now.left - room.left;
        if lies != self.at && lies == 0 {
            // Explorer laid its buttons out anew: back at once, unseen.
            self.at = target;
            move_to(list, target);
        } else if target != lies {
            self.at = lies;
            self.slide(target);
        }
    }

    fn slide(&mut self, to: i32) {
        let Some((_, list)) = buttons() else {
            return;
        };
        let from = self.at;
        let begun = Instant::now();
        loop {
            let passed = begun.elapsed().as_secs_f64() / SLIDE.as_secs_f64();
            if passed >= 1. {
                break;
            }
            // A little too far, and back: the icons settle like a spring.
            let (rest, spring) = (passed - 1., 1.2);
            let eased = 1. + (spring + 1.) * rest.powi(3) + spring * rest.powi(2);
            move_to(list, from + (f64::from(to - from) * eased).round() as i32);
            std::thread::sleep(Duration::from_millis(7));
        }
        move_to(list, to);
        self.at = to;
    }
}

#[cfg(test)]
mod tests {
    use super::{Keeper, buttons, rect, supported};
    use argus_view_logic::smoothing::{Orders, Taskbar};
    use std::time::Duration;

    /// With the desktop's own taskbar (Windows 10). Run by the build, not
    /// with the other tests.
    #[test]
    #[ignore = "moves the taskbar's buttons"]
    fn the_buttons_go_to_the_middle_and_come_back() {
        assert!(supported(), "needs Windows 10 or Server 2022");
        let lies = || {
            let (place, list) = buttons().expect("a taskbar");
            rect(list).unwrap().left - rect(place).unwrap().left
        };
        assert_eq!(lies(), 0);
        let orders = |taskbar, centre| Orders {
            taskbar,
            centre,
            dim: true,
            ..Orders::default()
        };
        let mut keeper = Keeper::new();
        for _ in 0..10 {
            keeper.keep(&orders(Taskbar::Clear, true), false);
            std::thread::sleep(Duration::from_millis(200));
        }
        let (place, _) = buttons().unwrap();
        println!(
            "room {:?}, buttons {}, at {}",
            rect(place),
            keeper.width,
            lies()
        );
        assert!(keeper.width > 0);
        assert_eq!(lies(), keeper.at);
        // The middle of a small display may lie before the room there is;
        // the buttons move all the same.
        keeper.slide(60);
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(lies(), 60);
        keeper.keep(&orders(Taskbar::Own, false), false);
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(lies(), 0);
        keeper.keep(&orders(Taskbar::Colors, true), false);
        std::thread::sleep(Duration::from_millis(500));
        keeper.end();
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(lies(), 0);
    }
}
