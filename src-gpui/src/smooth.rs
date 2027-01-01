//! Smoothing Windows (VieTask): a gliding mouse wheel, a ring at each click,
//! a clear or coloured taskbar and its buttons in the middle (`argus_view_logic::smoothing`). All off until
//! the user turns them on.
//!
//! The work is done by this program started once more with `--smooth`
//! (`helper`), so that a fault in it ends only it. It is told what to do
//! line by line on its standard input; when that closes, as it does however
//! this process ends, it puts the taskbar back and ends too. Should it be
//! the one to end, this process puts the taskbar back, and a file tells the
//! next start to, should both be gone at once.
mod helper;
mod ripple;
mod taskbar;
mod wheel;

use argus_core::collector::Snapshot;
use argus_view_logic::smoothing::{Orders, is_guarded};
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

pub use helper::run_mode;
pub use taskbar::{light as dark_text, supported as taskbar_supported};

/// The argument that makes this program the helper.
const ARGUMENT: &str = "--smooth";
/// In the application's local data folder while the taskbar is changed.
const FILE: &str = "smooth-taskbar.pending";
/// How often the helper is looked after.
const CHECK: Duration = Duration::from_secs(2);
/// How long the helper gets to put the taskbar back and end.
const END_WAIT: Duration = Duration::from_secs(2);

enum Message {
    Orders(Orders),
    Game(bool),
    Finish(Sender<()>),
}

static KEEPER: Mutex<Option<Sender<Message>>> = Mutex::new(None);
/// Whether the helper is wanted, so that samples are looked at.
static WANTED: AtomicBool = AtomicBool::new(false);
static GAME: AtomicBool = AtomicBool::new(false);
static FAILED: AtomicBool = AtomicBool::new(false);

/// Starts the thread that keeps the helper, and puts back a taskbar that a
/// session cut short left changed. Only the instance that owns `local_data`
/// calls this; without it `set` does nothing (tests).
pub fn install(local_data: &Path) {
    let (sender, receiver) = channel();
    let keeper = Keeper {
        file: local_data.join(FILE),
        orders: Orders::default(),
        helper: None,
    };
    match std::thread::Builder::new()
        .name("smooth".into())
        .spawn(move || keeper.run(&receiver))
    {
        Ok(_) => *KEEPER.lock().unwrap() = Some(sender),
        Err(error) => log::warn!("smoothing: no thread: {error}"),
    }
}

/// What to smooth from now on; with nothing, the helper ends.
pub fn set(orders: Orders) {
    WANTED.store(orders.any(), Ordering::Release);
    send(Message::Orders(orders));
}

/// Whether the helper ended by itself, or could not be started. Cleared by
/// the next `set`.
pub fn failed() -> bool {
    FAILED.load(Ordering::Acquire)
}

/// A new sample, from the sampler's thread: whether a game runs whose
/// anti-cheat program minds who listens to the mouse.
pub fn sample(snapshot: &Snapshot) {
    if !WANTED.load(Ordering::Acquire) {
        return;
    }
    let runs = snapshot.processes.iter().any(|p| is_guarded(&p.name));
    if GAME.swap(runs, Ordering::AcqRel) != runs {
        send(Message::Game(runs));
    }
}

/// Ends the helper before the app ends, within `END_WAIT`.
pub fn shutdown() {
    let Some(keeper) = KEEPER.lock().unwrap().take() else {
        return;
    };
    let (done, finished) = channel();
    if keeper.send(Message::Finish(done)).is_ok() {
        let _ = finished.recv_timeout(END_WAIT + Duration::from_secs(1));
    }
}

fn send(message: Message) {
    if let Some(keeper) = KEEPER.lock().unwrap().as_ref() {
        let _ = keeper.send(message);
    }
}

struct Helper {
    process: Child,
    orders: ChildStdin,
}

impl Helper {
    fn start() -> std::io::Result<Self> {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let mut process = Command::new(std::env::current_exe()?)
            .arg(ARGUMENT)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()?;
        let orders = process
            .stdin
            .take()
            .ok_or_else(|| std::io::Error::other("no input"))?;
        Ok(Self { process, orders })
    }

    fn tell(&mut self, orders: &Orders) -> std::io::Result<()> {
        let mut line = serde_json::to_string(orders).map_err(std::io::Error::other)?;
        line.push('\n');
        self.orders.write_all(line.as_bytes())?;
        self.orders.flush()
    }

    /// Closes its input and waits for it; whether it ended as it should.
    fn end(self) -> bool {
        let Self {
            mut process,
            orders,
        } = self;
        drop(orders);
        let by = Instant::now() + END_WAIT;
        while Instant::now() < by {
            match process.try_wait() {
                Ok(Some(status)) => return status.success(),
                Ok(None) => std::thread::sleep(Duration::from_millis(20)),
                Err(_) => break,
            }
        }
        let _ = process.kill();
        let _ = process.wait();
        false
    }
}

struct Keeper {
    file: PathBuf,
    orders: Orders,
    helper: Option<Helper>,
}

impl Keeper {
    fn run(mut self, receiver: &Receiver<Message>) {
        if self.file.exists() {
            log::warn!("smoothing: the last session left the taskbar changed; undoing it");
            self.taskbar_back();
        }
        loop {
            // Nothing to look after: sleeps until told.
            let message = if self.helper.is_some() {
                receiver.recv_timeout(CHECK)
            } else {
                receiver.recv().map_err(|_| RecvTimeoutError::Disconnected)
            };
            match message {
                Ok(Message::Orders(mut orders)) => {
                    orders.game_runs = GAME.load(Ordering::Acquire);
                    FAILED.store(false, Ordering::Release);
                    self.orders = orders;
                    self.apply();
                }
                Ok(Message::Game(runs)) => {
                    self.orders.game_runs = runs;
                    self.apply();
                }
                Ok(Message::Finish(done)) => {
                    self.orders = Orders::default();
                    self.apply();
                    let _ = done.send(());
                    return;
                }
                Err(RecvTimeoutError::Timeout) => self.look_after(),
                Err(RecvTimeoutError::Disconnected) => {
                    self.orders = Orders::default();
                    self.apply();
                    return;
                }
            }
        }
    }

    fn apply(&mut self) {
        if !self.orders.any() {
            if let Some(helper) = self.helper.take() {
                if helper.end() {
                    let _ = std::fs::remove_file(&self.file);
                } else {
                    self.taskbar_back();
                }
            }
            return;
        }
        // Ended by itself before: not started again until asked to.
        if FAILED.load(Ordering::Acquire) {
            return;
        }
        if self.orders.touches_taskbar()
            && let Err(error) = std::fs::write(&self.file, b"")
        {
            log::warn!("smoothing: the record was not written: {error}");
        }
        if self.helper.is_none() {
            match Helper::start() {
                Ok(helper) => self.helper = Some(helper),
                Err(error) => {
                    log::warn!("smoothing: the helper did not start: {error}");
                    FAILED.store(true, Ordering::Release);
                    return;
                }
            }
        }
        let told = self
            .helper
            .as_mut()
            .is_some_and(|helper| helper.tell(&self.orders).is_ok());
        if !told {
            self.gone();
        }
    }

    fn look_after(&mut self) {
        let ended = self
            .helper
            .as_mut()
            .is_some_and(|helper| !matches!(helper.process.try_wait(), Ok(None)));
        if ended {
            self.gone();
        }
    }

    /// The helper ended by itself. It is not started again: what ended it
    /// may end it each time.
    fn gone(&mut self) {
        log::warn!("smoothing: the helper ended by itself");
        if let Some(helper) = self.helper.take() {
            helper.end();
        }
        FAILED.store(true, Ordering::Release);
        self.taskbar_back();
    }

    fn taskbar_back(&self) {
        taskbar::restore();
        let _ = std::fs::remove_file(&self.file);
    }
}

// Shared with the threads of the helper: a thread that panicked (the
// release build ends instead) leaves plain values behind.
fn held<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|broken| broken.into_inner())
}
