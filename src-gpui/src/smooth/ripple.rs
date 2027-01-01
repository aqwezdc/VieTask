//! A ring that spreads from each click: a small window of its own that
//! neither takes input nor is ever in front. It exists only while it shows.
use super::held;
use argus_view_logic::smoothing::ring;
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{COLORREF, HWND, POINT, SIZE};
use windows::Win32::Graphics::Dwm::DwmGetColorizationColor;
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, HGDIOBJ,
    MONITOR_DEFAULTTONEAREST, MonitorFromPoint, SelectObject,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW,
    SW_SHOWNOACTIVATE, ShowWindow, ULW_ALPHA, UpdateLayeredWindow, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::{BOOL, w};

/// The ring's size on a display at 100 %, and how long it takes to spread.
const SIZE_AT_100: u32 = 72;
const SPREAD: Duration = Duration::from_millis(360);

static CLICK: Mutex<Option<(i32, i32)>> = Mutex::new(None);
static CLICKED: Condvar = Condvar::new();

/// Called from the hook: only leaves word.
pub fn click(at: POINT) {
    *held(&CLICK) = Some((at.x, at.y));
    CLICKED.notify_one();
}

pub fn start() {
    std::thread::spawn(|| {
        loop {
            let mut click = held(&CLICK);
            while click.is_none() {
                click = CLICKED
                    .wait(click)
                    .unwrap_or_else(|broken| broken.into_inner());
            }
            let at = click.take();
            drop(click);
            if let Some(at) = at {
                let _ = show(at);
            }
        }
    });
}

/// The colour Windows is set to, kept bright enough to be seen.
fn color() -> [u8; 3] {
    let (mut argb, mut opaque) = (0u32, BOOL(0));
    if unsafe { DwmGetColorizationColor(&mut argb, &mut opaque) }.is_err() {
        return [90, 170, 255];
    }
    let parts = [(argb >> 16) as u8, (argb >> 8) as u8, argb as u8];
    let brightest = u32::from(parts.into_iter().max().unwrap_or(0)).max(1);
    if brightest < 40 {
        return [200, 210, 225];
    }
    parts.map(|part| (u32::from(part) * 255 / brightest) as u8)
}

struct Canvas {
    window: HWND,
    context: windows::Win32::Graphics::Gdi::HDC,
    bitmap: windows::Win32::Graphics::Gdi::HBITMAP,
    before: HGDIOBJ,
    pixels: *mut u32,
    size: usize,
}

impl Canvas {
    fn new(size: usize) -> windows::core::Result<Self> {
        unsafe {
            let window = CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_TOPMOST
                    | WS_EX_TOOLWINDOW
                    | WS_EX_NOACTIVATE,
                w!("STATIC"),
                w!(""),
                WS_POPUP,
                0,
                0,
                size as i32,
                size as i32,
                None,
                None,
                None,
                None,
            )?;
            let context = CreateCompatibleDC(None);
            let about = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: size as i32,
                    biHeight: -(size as i32),
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut pixels = std::ptr::null_mut();
            let bitmap =
                match CreateDIBSection(Some(context), &about, DIB_RGB_COLORS, &mut pixels, None, 0)
                {
                    Ok(bitmap) => bitmap,
                    Err(error) => {
                        let _ = DeleteDC(context);
                        let _ = DestroyWindow(window);
                        return Err(error);
                    }
                };
            let before = SelectObject(context, bitmap.into());
            Ok(Self {
                window,
                context,
                bitmap,
                before,
                pixels: pixels.cast(),
                size,
            })
        }
    }

    fn draw(&self, at: POINT, progress: f64, color: [u8; 3]) -> windows::core::Result<()> {
        unsafe {
            let pixels = std::slice::from_raw_parts_mut(self.pixels, self.size * self.size);
            ring(self.size, progress, color, pixels);
            let side = self.size as i32;
            UpdateLayeredWindow(
                self.window,
                None,
                Some(&POINT {
                    x: at.x - side / 2,
                    y: at.y - side / 2,
                }),
                Some(&SIZE { cx: side, cy: side }),
                Some(self.context),
                Some(&POINT::default()),
                COLORREF(0),
                Some(&BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: 255,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                }),
                ULW_ALPHA,
            )
        }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.context, self.before);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.context);
            let _ = DestroyWindow(self.window);
        }
    }
}

fn show(at: (i32, i32)) -> windows::core::Result<()> {
    let mut at = POINT { x: at.0, y: at.1 };
    let (mut across, mut down) = (96, 96);
    unsafe {
        let monitor = MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut across, &mut down);
    }
    let canvas = Canvas::new((SIZE_AT_100 * across / 96) as usize)?;
    let color = color();
    let mut begun = Instant::now();
    canvas.draw(at, 0., color)?;
    unsafe {
        let _ = ShowWindow(canvas.window, SW_SHOWNOACTIVATE);
    }
    loop {
        // Clicked again: the ring starts over there.
        if let Some(next) = held(&CLICK).take() {
            at = POINT {
                x: next.0,
                y: next.1,
            };
            begun = Instant::now();
        }
        let progress = begun.elapsed().as_secs_f64() / SPREAD.as_secs_f64();
        if progress >= 1. {
            return Ok(());
        }
        canvas.draw(at, progress, color)?;
        let mut message = MSG::default();
        while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
            unsafe { DispatchMessageW(&message) };
        }
        std::thread::sleep(Duration::from_millis(7));
    }
}

#[cfg(test)]
mod tests {
    use super::{Canvas, POINT, color};

    #[test]
    fn a_ring_is_drawn_in_a_window_that_lets_clicks_through() {
        let canvas = Canvas::new(48).unwrap();
        canvas.draw(POINT { x: 100, y: 100 }, 0.3, color()).unwrap();
    }
}
