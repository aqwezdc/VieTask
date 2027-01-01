//! Gathers what "Check this computer" looks at
//! (`argus_view_logic::health`): everything is read on this computer, and
//! nothing is changed or sent.
use argus_core::collector::Snapshot;
use argus_view_logic::health::{Card, Facts, Finding, Screen, findings, remote};
use std::collections::HashMap;
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIFactory1,
};
use windows::Win32::Graphics::Gdi::{
    DEVMODEW, ENUM_CURRENT_SETTINGS, ENUM_DISPLAY_SETTINGS_MODE, EnumDisplaySettingsW,
};
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Registry::{
    HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegGetValueW,
};
use windows::core::{HSTRING, PCWSTR, s, w};

/// Looks the computer over. Takes a moment: not for the UI thread.
/// `clear_taskbar`: the taskbar shows the wallpaper.
pub fn check(snapshot: Option<&Snapshot>, clear_taskbar: bool) -> Vec<Finding> {
    findings(&gather(snapshot, clear_taskbar))
}

fn gather(snapshot: Option<&Snapshot>, clear_taskbar: bool) -> Facts {
    let (cards, displays) = cards();
    let mut facts = Facts {
        cards,
        screens: displays.iter().filter_map(|name| screen(name)).collect(),
        updates_off: number(
            w!(r"SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate\AU"),
            w!("NoAutoUpdate"),
        ) == Some(1),
        windows: crate::shell::os_build().zip(number(
            w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion"),
            w!("UBR"),
        )),
        long_term: long_term(),
        antivirus: antivirus(),
        drive: drive(),
        uptime_hours: unsafe { windows::Win32::System::SystemInformation::GetTickCount64() }
            / 3_600_000,
        dark_on_clear: clear_taskbar && crate::smooth::dark_text(),
        ..Facts::default()
    };
    if let Some(snapshot) = snapshot {
        facts.battery = !snapshot.hardware.batteries.is_empty();
        let memory = &snapshot.hardware.memory;
        facts.slots = (memory.slots_used, memory.slots_total);
        facts.memory = memory
            .slots
            .iter()
            .filter(|slot| slot.populated)
            .filter_map(|slot| slot.configured_speed.zip(slot.speed))
            .collect();
        facts.remote = remote(snapshot.processes.iter().map(|process| &*process.name));
    }
    facts
}

/// The graphics cards with how many screens each shows, and the screens'
/// device names.
fn cards() -> (Vec<Card>, Vec<String>) {
    // Windows lists a card once for each way to it.
    let mut cards: HashMap<(u32, i32), Card> = HashMap::new();
    let mut displays = Vec::new();
    unsafe {
        let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else {
            return Default::default();
        };
        for index in 0..16 {
            let Ok(adapter) = factory.EnumAdapters1(index) else {
                break;
            };
            let Ok(about) = adapter.GetDesc1() else {
                continue;
            };
            if about.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
                continue;
            }
            let card = cards
                .entry((about.AdapterLuid.LowPart, about.AdapterLuid.HighPart))
                .or_insert_with(|| Card {
                    name: text(&about.Description),
                    memory: about.DedicatedVideoMemory as u64,
                    screens: 0,
                });
            for output in 0..16 {
                let Ok(output) = adapter.EnumOutputs(output) else {
                    break;
                };
                if let Ok(about) = output.GetDesc()
                    && about.AttachedToDesktop.as_bool()
                {
                    card.screens += 1;
                    displays.push(text(&about.DeviceName));
                }
            }
        }
    }
    (cards.into_values().collect(), displays)
}

fn text(wide: &[u16]) -> String {
    let end = wide.iter().position(|&c| c == 0).unwrap_or(wide.len());
    String::from_utf16_lossy(&wide[..end])
}

fn screen(name: &str) -> Option<Screen> {
    let device = HSTRING::from(name);
    let mode = |index: ENUM_DISPLAY_SETTINGS_MODE| {
        let mut mode = DEVMODEW {
            dmSize: size_of::<DEVMODEW>() as u16,
            ..Default::default()
        };
        unsafe { EnumDisplaySettingsW(&device, index, &mut mode) }
            .as_bool()
            .then_some(mode)
    };
    let now = mode(ENUM_CURRENT_SETTINGS)?;
    let mut best = now.dmDisplayFrequency;
    for index in 0..4096 {
        let Some(other) = mode(ENUM_DISPLAY_SETTINGS_MODE(index)) else {
            break;
        };
        if (other.dmPelsWidth, other.dmPelsHeight) == (now.dmPelsWidth, now.dmPelsHeight) {
            best = best.max(other.dmDisplayFrequency);
        }
    }
    Some(Screen {
        name: name.to_owned(),
        rate: now.dmDisplayFrequency,
        best,
    })
}

/// Whether this edition of Windows has its own, longer time of updates.
fn long_term() -> bool {
    let mut edition = [0u16; 64];
    let mut size = size_of_val(&edition) as u32;
    let read = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion"),
            w!("EditionID"),
            RRF_RT_REG_SZ,
            None,
            Some(edition.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    let edition = text(&edition);
    read.is_ok() && (edition.contains("EnterpriseS") || edition.starts_with("Server"))
}

fn number(key: PCWSTR, value: PCWSTR) -> Option<u32> {
    let (mut number, mut size) = (0u32, size_of::<u32>() as u32);
    unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key,
            value,
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut number).cast()),
            Some(&mut size),
        )
    }
    .is_ok()
    .then_some(number)
}

/// Whether Windows holds the computer protected from viruses, whichever
/// program does it. None on a server, which does not keep track.
fn antivirus() -> Option<bool> {
    type Health = unsafe extern "system" fn(u32, *mut i32) -> i32;
    const ANTIVIRUS: u32 = 4;
    const GOOD: i32 = 0;
    const SNOOZE: i32 = 3;
    unsafe {
        let library = LoadLibraryW(w!("wscapi.dll")).ok()?;
        let found = GetProcAddress(library, s!("WscGetSecurityProviderHealth"))?;
        let health = std::mem::transmute::<unsafe extern "system" fn() -> isize, Health>(found);
        let mut state = 0;
        // S_FALSE: the service that knows does not run.
        (health(ANTIVIRUS, &mut state) == 0).then_some(state == GOOD || state == SNOOZE)
    }
}

/// The system drive's free and whole size.
fn drive() -> Option<(u64, u64)> {
    let root = std::env::var("SystemDrive").ok()? + r"\";
    let (mut free, mut total) = (0, 0);
    unsafe {
        GetDiskFreeSpaceExW(
            &HSTRING::from(root),
            Some(&mut free),
            Some(&mut total),
            None,
        )
    }
    .ok()?;
    Some((free, total))
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_computer_this_runs_on_can_be_looked_over() {
        let facts = super::gather(None, false);
        println!("{facts:?}");
        assert!(facts.windows.is_some_and(|(build, _)| build > 10000));
        assert!(facts.drive.is_some_and(|(free, total)| free < total));
        for screen in &facts.screens {
            assert!(screen.best >= screen.rate);
        }
    }
}
