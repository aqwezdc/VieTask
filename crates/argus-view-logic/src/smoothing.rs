//! Smoothing Windows (VieTask): a mouse wheel that glides instead of jumping,
//! and a taskbar that shows the wallpaper with its buttons in the middle.
//!
//! This holds the choices, the glide's arithmetic and what counts as a game;
//! `src-gpui/src/smooth` does the work, in a process of its own.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// The preferences.
pub const SCROLL: &str = "smooth.scroll";
pub const LEVEL: &str = "smooth.level";
/// Programs whose wheel is left alone (`Vec<String>`).
pub const SKIP: &str = "smooth.skip";
pub const TASKBAR: &str = "smooth.taskbar";
pub const CENTRE: &str = "smooth.centre";
/// Glass instead of clear while a window fills the screen above it.
pub const DIM: &str = "smooth.dim";
/// A ring that spreads from each click.
pub const RIPPLE: &str = "smooth.ripple";
/// At most this many programs are left alone by name.
pub const LIMIT: usize = 100;

/// One notch of a plain mouse wheel.
pub const NOTCH: i32 = 120;

/// How far the wheel glides.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Level {
    Short,
    #[default]
    Medium,
    Long,
}

impl Level {
    pub const ALL: [Self; 3] = [Self::Short, Self::Medium, Self::Long];

    pub const fn key(self) -> &'static str {
        match self {
            Self::Short => "short",
            Self::Medium => "medium",
            Self::Long => "long",
        }
    }

    pub fn of(key: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|level| level.key() == key)
            .unwrap_or_default()
    }

    /// The time in which a bit over half of what is left is scrolled, in
    /// seconds: the constant of an exponential approach.
    const fn constant(self) -> f64 {
        match self {
            Self::Short => 0.045,
            Self::Medium => 0.075,
            Self::Long => 0.120,
        }
    }
}

/// How the taskbar is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Taskbar {
    /// As Windows draws it.
    #[default]
    Own,
    Clear,
    Glass,
    /// Clear, in a colour that slowly goes round.
    Colors,
}

impl Taskbar {
    pub const ALL: [Self; 4] = [Self::Own, Self::Clear, Self::Glass, Self::Colors];

    pub const fn key(self) -> &'static str {
        match self {
            Self::Own => "own",
            Self::Clear => "clear",
            Self::Glass => "glass",
            Self::Colors => "colors",
        }
    }

    pub fn of(key: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|look| look.key() == key)
            .unwrap_or_default()
    }
}

/// What the smoothing process is told, one line of JSON at a time.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Orders {
    pub scroll: Option<Level>,
    /// Programs whose wheel is left alone, in lower case.
    pub skip: BTreeSet<String>,
    /// A game with an anti-cheat program runs: the wheel is not listened to
    /// at all, whatever is in front.
    pub game_runs: bool,
    pub taskbar: Taskbar,
    pub centre: bool,
    pub dim: bool,
    pub ripple: bool,
}

impl Orders {
    /// Whether there is anything to do.
    pub fn any(&self) -> bool {
        self.scroll.is_some() || self.ripple || self.touches_taskbar()
    }

    pub fn touches_taskbar(&self) -> bool {
        self.centre || self.taskbar != Taskbar::Own
    }
}

/// What is left of the wheel's turns, given out a little with every frame.
/// Everything turned is given out in the end, no more and no less.
#[derive(Clone, Debug, Default)]
pub struct Glide {
    left: f64,
    level: Level,
}

/// The farthest a glide runs ahead: turning on and on does not pile up a
/// scroll that goes on long after the hand has stopped.
const AHEAD: f64 = NOTCH as f64 * 30.;

impl Glide {
    pub fn idle(&self) -> bool {
        self.left == 0.
    }

    pub fn stop(&mut self) {
        self.left = 0.;
    }

    /// The wheel turned by `delta`. Turned back, what was left of the other
    /// way is dropped: the list answers the hand at once.
    pub fn turn(&mut self, delta: i32, level: Level) {
        self.level = level;
        let delta = f64::from(delta);
        if self.left * delta < 0. {
            self.left = 0.;
        }
        self.left = (self.left + delta).clamp(-AHEAD, AHEAD);
    }

    /// What to scroll for a frame `seconds` long.
    pub fn frame(&mut self, seconds: f64) -> i32 {
        if self.idle() {
            return 0;
        }
        let share = 1. - (-seconds.max(0.) / self.level.constant()).exp();
        let mut part = (self.left * share).round();
        // The tail would take forever in steps of nothing.
        if part == 0. {
            part = self.left.signum();
        }
        if self.left.abs() <= 2. || part.abs() >= self.left.abs() {
            part = self.left;
        }
        self.left -= part;
        part as i32
    }
}

/// Where the taskbar's buttons start, in pixels from the start of the room
/// they have (`room_start`, `room` wide on the screen), so that `buttons`
/// pixels of them lie in the middle of the taskbar. They never leave their
/// room: full, or beside wide toolbars, they stay as Windows has them.
pub fn centred(bar_start: i32, bar: i32, room_start: i32, room: i32, buttons: i32) -> i32 {
    let middle = bar_start + bar / 2;
    (middle - buttons / 2 - room_start).clamp(0, (room - buttons).max(0))
}

/// The taskbar's colour `seconds` after it began, as red, green and blue:
/// once round the colour wheel in `ROUND` seconds, soft enough for white and
/// for black text.
pub fn round_color(seconds: f64) -> [u8; 3] {
    const ROUND: f64 = 36.;
    let hue = (seconds / ROUND).rem_euclid(1.) * 6.;
    let (low, high) = (0.28, 0.82);
    let part = |offset: f64| {
        let at = (hue + offset).rem_euclid(6.);
        let share = if at < 1. {
            at
        } else if at < 3. {
            1.
        } else if at < 4. {
            4. - at
        } else {
            0.
        };
        ((low + (high - low) * share) * 255.).round() as u8
    };
    [part(2.), part(0.), part(4.)]
}

/// A frame of the ring a click leaves, `size` pixels square: colours with
/// their alpha multiplied in, as layered windows take them. `progress` runs
/// from 0 to 1.
pub fn ring(size: usize, progress: f64, color: [u8; 3], pixels: &mut [u32]) {
    let eased = 1. - (1. - progress.clamp(0., 1.)).powi(3);
    let middle = (size as f64 - 1.) / 2.;
    let radius = middle * (0.15 + 0.8 * eased);
    let width = (size as f64 / 24.).max(1.5) * (1. - 0.6 * eased);
    let strength = (1. - eased).powf(0.8);
    for (index, pixel) in pixels.iter_mut().take(size * size).enumerate() {
        let (x, y) = (
            (index % size) as f64 - middle,
            (index / size) as f64 - middle,
        );
        let distance = x.hypot(y);
        let edge = (width / 2. + 0.5 - (distance - radius).abs()).clamp(0., 1.);
        let inside = if distance < radius { 0.16 } else { 0. };
        let alpha = (edge * 0.85).max(inside) * strength;
        let channel = |value: u8| (f64::from(value) * alpha).round() as u32;
        *pixel = ((alpha * 255.).round() as u32) << 24
            | channel(color[0]) << 16
            | channel(color[1]) << 8
            | channel(color[2]);
    }
}

/// Folders games are installed in, as parts of a path in lower case.
const GAMES: [&str; 12] = [
    r"\riot games\",
    r"\steamapps\common\",
    r"\xboxgames\",
    r"\garena\",
    r"\roblox\versions\",
    r"\battle.net\",
    r"\ubisoft game launcher\games\",
    r"\ea games\",
    r"\gog galaxy\games\",
    r"\gog games\",
    r"\epic games\games\",
    r"\games\",
];

/// Whether the program at `path` is taken for a game while it is in front.
pub fn is_game(path: &str) -> bool {
    let path = path.to_lowercase();
    GAMES.iter().any(|folder| path.contains(folder))
}

/// Games whose anti-cheat programs look at what listens to the mouse. While
/// one runs, nothing does.
const GUARDED: [&str; 14] = [
    "league of legends.exe",
    "valorant-win64-shipping.exe",
    "cs2.exe",
    "r5apex.exe",
    "r5apex_dx12.exe",
    "fortniteclient-win64-shipping.exe",
    "tslgame.exe",
    "robloxplayerbeta.exe",
    "rainbowsix.exe",
    "rainbowsix_dx11.exe",
    "rustclient.exe",
    "escapefromtarkov.exe",
    "deltaforceclient-win64-shipping.exe",
    "fczf.exe",
];

pub fn is_guarded(name: &str) -> bool {
    GUARDED.iter().any(|game| name.eq_ignore_ascii_case(game))
}

/// Programs that fill the screen without being games.
const READERS: [&str; 12] = [
    "chrome.exe",
    "msedge.exe",
    "brave.exe",
    "firefox.exe",
    "opera.exe",
    "vivaldi.exe",
    "browser.exe",
    "explorer.exe",
    "code.exe",
    "winword.exe",
    "excel.exe",
    "powerpnt.exe",
];

/// Whether a window of `name` that fills its screen may be a game.
pub fn may_play(name: &str) -> bool {
    !READERS
        .iter()
        .any(|reader| name.eq_ignore_ascii_case(reader))
}

#[cfg(test)]
mod tests {
    use super::{
        Glide, Level, NOTCH, Orders, Taskbar, centred, is_game, is_guarded, may_play, ring,
        round_color,
    };

    fn run(glide: &mut Glide) -> Vec<i32> {
        let mut parts = Vec::new();
        while !glide.idle() {
            parts.push(glide.frame(1. / 144.));
            assert!(parts.len() < 1000, "never ends");
        }
        parts
    }

    #[test]
    fn a_notch_is_given_out_whole_in_steps_that_shrink() {
        for level in Level::ALL {
            for turned in [NOTCH, -NOTCH, 3 * NOTCH] {
                let mut glide = Glide::default();
                glide.turn(turned, level);
                let parts = run(&mut glide);
                assert_eq!(parts.iter().sum::<i32>(), turned, "{level:?}");
                assert!(parts.len() > 10, "{level:?}: {parts:?}");
                assert!(parts[0].abs() > parts[parts.len() / 2].abs());
                // Gone well within a second, or it would feel like ice.
                assert!(parts.len() < 144, "{level:?}: {}", parts.len());
            }
        }
    }

    #[test]
    fn a_longer_level_glides_longer() {
        let frames = |level| {
            let mut glide = Glide::default();
            glide.turn(NOTCH, level);
            run(&mut glide).len()
        };
        assert!(frames(Level::Short) < frames(Level::Medium));
        assert!(frames(Level::Medium) < frames(Level::Long));
    }

    #[test]
    fn turning_back_answers_at_once_and_turning_on_does_not_pile_up() {
        let mut glide = Glide::default();
        glide.turn(5 * NOTCH, Level::Long);
        glide.frame(0.007);
        glide.turn(-NOTCH, Level::Long);
        assert!(glide.frame(0.007) < 0);
        for _ in 0..1000 {
            glide.turn(NOTCH, Level::Long);
        }
        assert!(run(&mut glide).iter().sum::<i32>() <= 30 * NOTCH);
    }

    #[test]
    fn a_slow_frame_gives_out_no_more_than_is_left() {
        let mut glide = Glide::default();
        glide.turn(NOTCH, Level::Short);
        assert_eq!(glide.frame(10.), NOTCH);
        assert!(glide.idle());
        assert_eq!(glide.frame(10.), 0);
    }

    #[test]
    fn buttons_lie_in_the_middle_and_never_leave_their_room() {
        // A 2560 taskbar, room from 145 on, 2000 wide.
        assert_eq!(centred(0, 2560, 145, 2000, 600), 1280 - 300 - 145);
        // Toolbars on the right leave little room: as far as it goes.
        assert_eq!(centred(0, 2560, 145, 900, 600), 300);
        // No room to spare.
        assert_eq!(centred(0, 2560, 145, 500, 600), 0);
        // Room that starts past the middle.
        assert_eq!(centred(0, 1000, 700, 300, 100), 0);
        // A second display to the left of the first.
        assert_eq!(centred(-1920, 1920, -1800, 1600, 200), 740);
    }

    #[test]
    fn games_are_told_by_their_folder_or_name() {
        assert!(is_game(
            r"C:\Riot Games\League of Legends\Game\League of Legends.exe"
        ));
        assert!(is_game(r"D:\SteamLibrary\steamapps\common\x\x.exe"));
        assert!(!is_game(
            r"C:\Program Files\Google\Chrome\Application\chrome.exe"
        ));
        assert!(is_guarded("VALORANT-Win64-Shipping.exe") && !is_guarded("chrome.exe"));
        assert!(may_play("x.exe") && !may_play("Chrome.exe"));
    }

    #[test]
    fn orders_survive_the_way_to_the_other_process() {
        let orders = Orders {
            scroll: Some(Level::Long),
            skip: ["excel.exe".to_owned()].into(),
            game_runs: true,
            taskbar: Taskbar::Glass,
            centre: true,
            dim: true,
            ripple: true,
        };
        let line = serde_json::to_string(&orders).unwrap();
        assert!(!line.contains('\n'));
        assert_eq!(serde_json::from_str::<Orders>(&line).unwrap(), orders);
        assert!(orders.any() && !Orders::default().any());
        for level in Level::ALL {
            assert_eq!(Level::of(level.key()), level);
        }
        for look in Taskbar::ALL {
            assert_eq!(Taskbar::of(look.key()), look);
        }
    }

    #[test]
    fn the_colour_goes_round_without_a_jump() {
        let mut before = round_color(0.);
        for step in 1..=360 {
            let now = round_color(f64::from(step) / 10.);
            for (a, b) in before.iter().zip(&now) {
                assert!(a.abs_diff(*b) < 6, "{before:?} {now:?}");
            }
            before = now;
        }
        assert_eq!(round_color(0.), round_color(36.));
        assert_ne!(round_color(0.), round_color(12.));
    }

    #[test]
    fn the_ring_spreads_and_fades_with_its_alpha_multiplied_in() {
        let size = 48;
        let alpha = |progress| {
            let mut pixels = vec![0; size * size];
            ring(size, progress, [200, 120, 40], &mut pixels);
            for pixel in &pixels {
                let a = pixel >> 24;
                assert!((pixel >> 16 & 255) <= a && (pixel & 255) <= a, "{pixel:x}");
            }
            pixels.iter().map(|pixel| pixel >> 24).max().unwrap()
        };
        assert!(alpha(0.) > alpha(0.3) && alpha(0.3) > alpha(0.7));
        assert_eq!(alpha(1.), 0);
    }
}
