//! Which processes play or record sound now (VieTask), as the volume mixer
//! knows them: a call, music, a stream. Nothing is recorded or changed.
use std::collections::HashSet;
use windows::Win32::Media::Audio::{
    AudioSessionStateActive, DEVICE_STATE_ACTIVE, IAudioSessionControl2, IAudioSessionManager2,
    IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, eAll,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::core::Interface;

/// The processes with an open stream on any device, none where Windows does
/// not say. Takes a few milliseconds: not for the UI thread.
pub fn active() -> HashSet<u32> {
    let mut pids = HashSet::new();
    unsafe {
        // Once for the thread; later calls only count.
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let Ok(devices) =
            CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
                .and_then(|all| all.EnumAudioEndpoints(eAll, DEVICE_STATE_ACTIVE))
        else {
            return pids;
        };
        for index in 0..devices.GetCount().unwrap_or(0) {
            if let Ok(device) = devices.Item(index) {
                let _ = sessions(&device, &mut pids);
            }
        }
    }
    pids.remove(&0);
    pids
}

fn sessions(device: &IMMDevice, pids: &mut HashSet<u32>) -> windows::core::Result<()> {
    unsafe {
        let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;
        let all = manager.GetSessionEnumerator()?;
        for index in 0..all.GetCount()? {
            let Ok(session) = all.GetSession(index) else {
                continue;
            };
            if session.GetState() == Ok(AudioSessionStateActive)
                && let Ok(pid) = session
                    .cast::<IAudioSessionControl2>()
                    .and_then(|session| session.GetProcessId())
            {
                pids.insert(pid);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn asking_works_with_and_without_a_sound_device() {
        // A build machine has none; a desktop has some. Neither may fail.
        assert!(!super::active().contains(&0));
    }
}
