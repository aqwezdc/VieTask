//! Game mode (VietTask): lowers the chosen programs while it is on and gives
//! them their priority back after (`argus_view_logic::game_mode` decides).
//!
//! A thread of its own does the work, woken by the samples the list already
//! takes, so that nothing is asked of Windows on the UI thread. What was
//! lowered is written to a file before it is, and the file is removed once
//! all is undone: a start that finds one undoes it. Game mode itself is
//! never on at start.
use crate::commands;
use crate::native_runtime::HostServices;
use argus_core::collector::Snapshot;
use argus_view_logic::game_mode::{LOWERED, Lowered, confirm, plan};
use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// In the application's local data folder.
const FILE: &str = "game-mode.json";
/// How long an exit waits for the priorities to go back.
const EXIT_WAIT: Duration = Duration::from_secs(3);

enum Message {
    /// The programs to keep lowered, in lower case; none with game mode off.
    Programs(BTreeSet<String>),
    Sample(Arc<Snapshot>),
    Finish(Sender<()>),
}

static WORKER: Mutex<Option<Sender<Message>>> = Mutex::new(None);
static ON: AtomicBool = AtomicBool::new(false);
/// Whether the thread wants the samples: on, or with something to undo.
static LISTENING: AtomicBool = AtomicBool::new(false);
static LOWERED_COUNT: AtomicUsize = AtomicUsize::new(0);
static REFUSED_COUNT: AtomicUsize = AtomicUsize::new(0);

/// Starts the thread, and undoes what a session that was cut short left.
/// Only the instance that owns `local_data` calls this.
pub fn install(host: &HostServices, local_data: &Path) {
    let file = local_data.join(FILE);
    let held = read(&file);
    LISTENING.store(!held.is_empty(), Ordering::Release);
    if !held.is_empty() {
        log::warn!(
            "game mode: the last session left {} processes lowered; undoing it",
            held.len()
        );
    }
    let (sender, receiver) = channel();
    let worker = Worker {
        host: host.clone(),
        file,
        held,
        refused: HashSet::new(),
        left: HashSet::new(),
        programs: BTreeSet::new(),
        latest: None,
    };
    match std::thread::Builder::new()
        .name("game-mode".into())
        .spawn(move || worker.run(&receiver))
    {
        Ok(_) => *WORKER.lock().unwrap() = Some(sender),
        Err(error) => log::warn!("game mode: no thread: {error}"),
    }
}

pub fn on() -> bool {
    ON.load(Ordering::Acquire)
}

/// How many processes are lowered now, and how many did not allow it.
pub fn counts() -> (usize, usize) {
    (
        LOWERED_COUNT.load(Ordering::Acquire),
        REFUSED_COUNT.load(Ordering::Acquire),
    )
}

/// Turns game mode on or off, or takes up a changed list; `latest` lets it
/// act at once rather than with the next sample.
pub fn set(on: bool, programs: &[String], latest: Option<Arc<Snapshot>>) {
    ON.store(on, Ordering::Release);
    LISTENING.store(true, Ordering::Release);
    let programs = if on {
        programs.iter().map(|name| name.to_lowercase()).collect()
    } else {
        BTreeSet::new()
    };
    send(Message::Programs(programs));
    if let Some(latest) = latest {
        send(Message::Sample(latest));
    }
}

/// A new sample, from the sampler's thread.
pub fn sample(snapshot: Arc<Snapshot>) {
    if LISTENING.load(Ordering::Acquire) {
        send(Message::Sample(snapshot));
    }
}

/// Gives every priority back before the app ends, within `EXIT_WAIT`. What
/// is not done by then is in the file for the next start.
pub fn shutdown() {
    ON.store(false, Ordering::Release);
    let Some(worker) = WORKER.lock().unwrap().take() else {
        return;
    };
    let (done, finished) = channel();
    if worker.send(Message::Finish(done)).is_ok() && finished.recv_timeout(EXIT_WAIT).is_err() {
        log::warn!("game mode: priorities not restored in time; left to the next start");
    }
}

fn send(message: Message) {
    if let Some(worker) = WORKER.lock().unwrap().as_ref() {
        let _ = worker.send(message);
    }
}

struct Worker {
    host: HostServices,
    file: PathBuf,
    held: Vec<Lowered>,
    /// Processes whose priority could not be changed: not asked again.
    refused: HashSet<(u32, i64)>,
    /// Processes given another priority after they were lowered: that choice
    /// stands until game mode is set again.
    left: HashSet<(u32, i64)>,
    programs: BTreeSet<String>,
    latest: Option<Arc<Snapshot>>,
}

impl Worker {
    fn run(mut self, receiver: &Receiver<Message>) {
        while let Ok(message) = receiver.recv() {
            match message {
                Message::Programs(programs) => {
                    self.programs = programs;
                    self.refused.clear();
                    self.left.clear();
                }
                Message::Sample(snapshot) => {
                    self.latest = Some(snapshot);
                    self.apply();
                }
                Message::Finish(done) => {
                    self.programs.clear();
                    self.latest = self.host.latest().0.read().unwrap().clone();
                    self.apply();
                    let _ = done.send(());
                    return;
                }
            }
        }
    }

    fn apply(&mut self) {
        // Kept no longer than needed: a sample is large.
        let latest = self.latest.take();
        let Some(snapshot) = latest.filter(|latest| !latest.processes.is_empty()) else {
            // An exit before the first sample: the record is all there is to
            // go by. Each process is named by its birth, too.
            if self.programs.is_empty() {
                self.raise(&self.held.clone());
                self.settled();
            }
            return;
        };
        confirm(&mut self.held, &snapshot.processes);
        let mut plan = plan(
            &snapshot.processes,
            &self.programs,
            foreground(),
            &self.held,
        );
        plan.lower.retain(|lowered| {
            let process = (lowered.pid, lowered.create_time);
            !self.refused.contains(&process) && !self.left.contains(&process)
        });
        if !plan.forget.is_empty() {
            self.left
                .extend(plan.forget.iter().map(|held| (held.pid, held.create_time)));
            self.held.retain(|held| !plan.forget.contains(held));
        }
        self.raise(&plan.raise);
        if !plan.lower.is_empty() {
            self.held.extend(plan.lower.iter().cloned());
            // On disk before the first change; without it nothing is changed,
            // as a crash could then leave programs lowered.
            if write(&self.file, &self.held) {
                for lowered in &plan.lower {
                    if !self.set(lowered, LOWERED) {
                        self.refused.insert((lowered.pid, lowered.create_time));
                        self.held.retain(|held| held != lowered);
                    }
                }
            } else {
                self.held.retain(|held| !plan.lower.contains(held));
            }
        }
        if !(plan.lower.is_empty() && plan.raise.is_empty() && plan.forget.is_empty()) {
            write(&self.file, &self.held);
        }
        self.settled();
    }

    /// Gives `lowered` their priorities back. One that fails has ended, or
    /// will not let itself be changed: asking again would not help.
    fn raise(&mut self, lowered: &[Lowered]) {
        for lowered in lowered {
            self.set(lowered, lowered.priority);
            self.held.retain(|held| held != lowered);
        }
        if !lowered.is_empty() {
            write(&self.file, &self.held);
        }
    }

    fn set(&self, process: &Lowered, priority: argus_core::actions::Priority) -> bool {
        commands::set_priority(self.host.app(), process.pid, process.create_time, priority).is_ok()
    }

    fn settled(&self) {
        LOWERED_COUNT.store(self.held.len(), Ordering::Release);
        REFUSED_COUNT.store(self.refused.len(), Ordering::Release);
        // Turned on meanwhile, `set` has asked for samples itself; its
        // message is still to come.
        if self.programs.is_empty() && self.held.is_empty() && !on() {
            LISTENING.store(false, Ordering::Release);
            if on() {
                LISTENING.store(true, Ordering::Release);
            }
        }
    }
}

/// The process whose window is in front.
fn foreground() -> Option<u32> {
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid)) };
    (pid != 0).then_some(pid)
}

fn read(file: &Path) -> Vec<Lowered> {
    let mut held: Vec<Lowered> = std::fs::read(file)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    // One the next sample does not show lowered is not ours to change.
    for lowered in &mut held {
        lowered.seen = true;
    }
    held
}

/// Whether the file now tells `held`: gone when nothing is.
fn write(file: &Path, held: &[Lowered]) -> bool {
    let result = if held.is_empty() {
        match std::fs::remove_file(file) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    } else {
        let next = file.with_extension("json.new");
        serde_json::to_vec(held)
            .map_err(std::io::Error::other)
            .and_then(|bytes| std::fs::write(&next, bytes))
            .and_then(|()| std::fs::rename(&next, file))
    };
    if let Err(error) = &result {
        log::warn!("game mode: the record was not written: {error}");
    }
    result.is_ok()
}

#[cfg(test)]
mod tests {
    use super::{Message, Worker, read, write};
    use crate::native_runtime::Host;
    use argus_core::actions::Priority;
    use argus_core::{ProcessBirthMs, ProcessRow, Snapshot};
    use argus_view_logic::game_mode::Lowered;
    use std::collections::{BTreeSet, HashSet};
    use std::os::windows::io::AsRawHandle;
    use std::os::windows::process::CommandExt;
    use std::process::{Child, Command, Stdio};
    use std::sync::Arc;
    use std::sync::mpsc::channel;
    use windows::Win32::Foundation::{FILETIME, HANDLE};
    use windows::Win32::System::Threading::{
        BELOW_NORMAL_PRIORITY_CLASS, GetPriorityClass, GetProcessTimes, NORMAL_PRIORITY_CLASS,
    };

    #[test]
    fn the_record_comes_back_and_goes_when_nothing_is_lowered() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("game-mode.json");
        let held = [Lowered {
            pid: 7,
            create_time: 1_700_000_000_000,
            priority: Priority::High,
            seen: false,
        }];
        assert!(write(&file, &held));
        let back = read(&file);
        assert_eq!((back.len(), back[0].pid, back[0].seen), (1, 7, true));
        assert_eq!(back[0].priority, Priority::High);
        assert!(write(&file, &[]) && !file.exists());
        assert!(write(&file, &[]), "nothing to remove is no failure");
        std::fs::write(&file, b"not a record").unwrap();
        assert!(read(&file).is_empty());
    }

    /// A program of our own that runs for a minute, ended with the test.
    struct Program(Child);

    impl Drop for Program {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    impl Program {
        fn start(image: &std::path::Path) -> Self {
            let child = Command::new(image)
                .args(["-n", "60", "127.0.0.1"])
                // Not that of the test run, which may itself be lowered.
                .creation_flags(NORMAL_PRIORITY_CLASS.0)
                .stdout(Stdio::null())
                .spawn()
                .unwrap();
            Self(child)
        }

        fn handle(&self) -> HANDLE {
            HANDLE(self.0.as_raw_handle())
        }

        fn class(&self) -> u32 {
            unsafe { GetPriorityClass(self.handle()) }
        }

        fn row(&self, image: &std::path::Path, base_priority: i32) -> ProcessRow {
            let (mut created, mut other) = (FILETIME::default(), [FILETIME::default(); 3]);
            let [exited, kernel, user] = &mut other;
            unsafe { GetProcessTimes(self.handle(), &mut created, exited, kernel, user) }.unwrap();
            let ticks =
                (i64::from(created.dwHighDateTime) << 32) | i64::from(created.dwLowDateTime);
            ProcessRow {
                pid: self.0.id(),
                create_time: ProcessBirthMs(ticks / 10_000 - 11_644_473_600_000),
                name: "VietTask-thu.exe".into(),
                path: Some(image.to_str().unwrap().into()),
                session_id: 1,
                base_priority,
                ..Default::default()
            }
        }
    }

    /// With a real process: lowered while on, given back when the app ends,
    /// and given back by the next start when the app was killed.
    #[test]
    fn a_real_process_is_lowered_and_given_back() {
        let dir = tempfile::tempdir().unwrap();
        let image = dir.path().join("VietTask-thu.exe");
        let windows = std::env::var("SystemRoot").unwrap();
        std::fs::copy(format!(r"{windows}\System32\PING.EXE"), &image).unwrap();
        let program = Program::start(&image);
        let normal = NORMAL_PRIORITY_CLASS.0;
        let below = BELOW_NORMAL_PRIORITY_CLASS.0;
        assert_eq!(program.class(), normal);
        let file = dir.path().join("game-mode.json");
        let sample = |base_priority| {
            Arc::new(Snapshot {
                processes: vec![program.row(&image, base_priority)],
                ..Default::default()
            })
        };
        let worker = |held| Worker {
            host: Host::for_test("vn.viettask.taskmanager.test.game-mode", dir.path()),
            file: file.clone(),
            held,
            refused: HashSet::new(),
            left: HashSet::new(),
            programs: BTreeSet::new(),
            latest: None,
        };
        let on = || Message::Programs(BTreeSet::from(["viettask-thu.exe".to_owned()]));
        let run = |worker: Worker, messages: Vec<Message>| {
            let (sender, receiver) = channel();
            for message in messages {
                sender.send(message).unwrap();
            }
            drop(sender);
            worker.run(&receiver);
        };

        // Killed while on: the thread stops without giving anything back.
        run(worker(Vec::new()), vec![on(), Message::Sample(sample(8))]);
        assert_eq!(program.class(), below);
        let left = read(&file);
        assert_eq!(left.len(), 1);
        // The next start undoes it with its first sample.
        run(worker(left), vec![Message::Sample(sample(6))]);
        assert_eq!(program.class(), normal);
        assert!(!file.exists());

        // On, then the app ends.
        let (done, finished) = channel();
        run(
            worker(Vec::new()),
            vec![on(), Message::Sample(sample(8)), Message::Finish(done)],
        );
        finished.try_recv().unwrap();
        assert_eq!(program.class(), normal);
        assert!(!file.exists());
    }
}
