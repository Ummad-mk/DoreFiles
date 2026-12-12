//! Offline Doraemon-style mascot controller, JSON line picker, and event bus.
//!
//! No AI, LLM, or network calls. All lines are loaded from local `data/mascot_lines.json`
//! (and `data/mascot_lines_spicy.json` when Spicy mode is enabled), falling back to the
//! bundled JSON files compiled into the binary.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use serde::Deserialize;

const EMBEDDED_MILD: &str = include_str!("../../../data/mascot_lines.json");
const EMBEDDED_SPICY: &str = include_str!("../../../data/mascot_lines_spicy.json");

/// Visual & behavioral states for the floating mascot widget.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MascotState {
    #[default]
    Idle,
    Blink,
    ClickReact,
    Worried,
    Happy,
    Sleepy,
    Eating,
    PocketRummage,
    Annoyed,
}

/// Categories stored in `mascot_lines.json` / `mascot_lines_spicy.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LineCategory {
    Click,
    Idle,
    ToggleOn,
    ToggleOff,
    DriveFull,
    DriveEmpty,
    Delete,
    EmptyFolder,
    LoadingSlow,
    Error,
    RapidClick,
}

impl LineCategory {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Click => "click",
            Self::Idle => "idle",
            Self::ToggleOn => "toggle_on",
            Self::ToggleOff => "toggle_off",
            Self::DriveFull => "drive_full",
            Self::DriveEmpty => "drive_empty",
            Self::Delete => "delete",
            Self::EmptyFolder => "empty_folder",
            Self::LoadingSlow => "loading_slow",
            Self::Error => "error",
            Self::RapidClick => "rapid_click",
        }
    }
}

/// Events emitted by any part of the app onto the mascot event bus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MascotEvent {
    Click,
    RapidClick,
    Idle,
    ToggleOn { id: String },
    ToggleOff { id: String },
    DriveFull { drive: String, pct: u8 },
    DriveEmpty { drive: String, pct: u8 },
    Delete { permanent: bool },
    Cut,
    Copy,
    Paste,
    Compress,
    Extract,
    EmptyFolder,
    LoadingStart,
    LoadingSlow,
    LoadingEnd,
    Error { message: String },
    DestructiveWarn { action: String },
    UserActivity,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ToggleLinePair {
    #[serde(default)]
    pub on: Vec<String>,
    #[serde(default)]
    pub off: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct MascotLineBook {
    #[serde(default)]
    pub click: Vec<String>,
    #[serde(default)]
    pub idle: Vec<String>,
    #[serde(default)]
    pub toggle_on: Vec<String>,
    #[serde(default)]
    pub toggle_off: Vec<String>,
    #[serde(default)]
    pub drive_full: Vec<String>,
    #[serde(default)]
    pub drive_empty: Vec<String>,
    #[serde(default)]
    pub delete: Vec<String>,
    #[serde(default)]
    pub empty_folder: Vec<String>,
    #[serde(default)]
    pub loading_slow: Vec<String>,
    #[serde(default)]
    pub error: Vec<String>,
    #[serde(default)]
    pub rapid_click: Vec<String>,
    #[serde(default)]
    pub per_toggle: HashMap<String, ToggleLinePair>,
}

impl MascotLineBook {
    pub fn pool(&self, cat: LineCategory) -> &[String] {
        match cat {
            LineCategory::Click => &self.click,
            LineCategory::Idle => &self.idle,
            LineCategory::ToggleOn => &self.toggle_on,
            LineCategory::ToggleOff => &self.toggle_off,
            LineCategory::DriveFull => &self.drive_full,
            LineCategory::DriveEmpty => &self.drive_empty,
            LineCategory::Delete => &self.delete,
            LineCategory::EmptyFolder => &self.empty_folder,
            LineCategory::LoadingSlow => &self.loading_slow,
            LineCategory::Error => &self.error,
            LineCategory::RapidClick => &self.rapid_click,
        }
    }

    /// Loads `data/mascot_lines.json` (or spicy) from disk if present, else embedded JSON.
    pub fn load(spicy: bool) -> Self {
        let filename = if spicy { "mascot_lines_spicy.json" } else { "mascot_lines.json" };
        for dir in candidate_data_dirs() {
            let path = dir.join(filename);
            if let Ok(text) = std::fs::read_to_string(&path) {
                if let Ok(book) = serde_json::from_str::<MascotLineBook>(&text) {
                    return book;
                }
            }
        }
        let raw = if spicy { EMBEDDED_SPICY } else { EMBEDDED_MILD };
        serde_json::from_str(raw).unwrap_or_default()
    }
}

fn candidate_data_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            dirs.push(parent.join("data"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        dirs.push(cwd.join("data"));
    }
    dirs
}

/// Deterministic/fast Xorshift64 PRNG so we need no extra RNG crate.
struct FastRng(u64);

impl FastRng {
    fn from_clock() -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9E37_79B9_7F4A_7C15);
        Self(nanos | 1)
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn shuffle<T>(&mut self, slice: &mut [T]) {
        for i in (1..slice.len()).rev() {
            let j = (self.next_u64() as usize) % (i + 1);
            slice.swap(i, j);
        }
    }
}

/// Shuffles each category pool and consumes it without repeating the same line twice in a row.
pub struct LinePicker {
    book: MascotLineBook,
    queues: HashMap<String, VecDeque<String>>,
    last_line: HashMap<String, String>,
    rng: FastRng,
}

impl LinePicker {
    pub fn new(book: MascotLineBook) -> Self {
        Self::with_seed(book, FastRng::from_clock().next_u64())
    }

    pub fn with_seed(book: MascotLineBook, seed: u64) -> Self {
        Self {
            book,
            queues: HashMap::new(),
            last_line: HashMap::new(),
            rng: FastRng(seed | 1),
        }
    }

    pub fn set_book(&mut self, book: MascotLineBook) {
        self.book = book;
        self.reset_history();
    }

    pub fn reset_history(&mut self) {
        self.queues.clear();
        self.last_line.clear();
    }

    pub fn pick(&mut self, cat: LineCategory) -> String {
        let key = cat.as_str().to_string();
        let pool = self.book.pool(cat).to_vec();
        if pool.is_empty() {
            // Fallback to `click` pool if non-click pool is empty, else static fallback.
            if cat != LineCategory::Click && !self.book.click.is_empty() {
                return self.pick_from_pool("click", &self.book.click.clone());
            }
            return "My 4D pocket is mysteriously empty right now.".to_string();
        }
        self.pick_from_pool(&key, &pool)
    }

    pub fn pick_toggle(&mut self, id: &str, on: bool) -> String {
        if let Some(pair) = self.book.per_toggle.get(id) {
            let specific = if on { &pair.on } else { &pair.off };
            if !specific.is_empty() {
                let key = format!("toggle:{id}:{}", if on { "on" } else { "off" });
                return self.pick_from_pool(&key, &specific.clone());
            }
        }
        self.pick(if on { LineCategory::ToggleOn } else { LineCategory::ToggleOff })
    }

    fn pick_from_pool(&mut self, key: &str, pool: &[String]) -> String {
        if pool.is_empty() {
            return "My 4D pocket is mysteriously empty right now.".to_string();
        }
        let queue = self.queues.entry(key.to_string()).or_default();
        if queue.is_empty() {
            let mut fresh = pool.to_vec();
            self.rng.shuffle(&mut fresh);
            // Avoid repeating the previous line across a reshuffle boundary.
            if fresh.len() > 1 {
                if let Some(prev) = self.last_line.get(key) {
                    if fresh.first() == Some(prev) {
                        let last = fresh.len() - 1;
                        fresh.swap(0, last);
                    }
                }
            }
            *queue = VecDeque::from(fresh);
        }
        let chosen = queue.pop_front().unwrap_or_default();
        self.last_line.insert(key.to_string(), chosen.clone());
        chosen
    }
}

/// Active speech bubble payload displayed by the floating mascot widget.
#[derive(Debug, Clone)]
pub struct SpeechBubble {
    pub text: String,
    pub shown_at: Instant,
    pub duration: Duration,
    pub gadget_icon: Option<&'static str>,
    pub warning: bool,
    /// `1` = left eye wink, `2` = right eye wink (randomized whenever he speaks).
    pub wink_eye: u8,
}

/// Snapshot read by the GPUI mascot widget on render.
#[derive(Debug, Clone)]
pub struct MascotSnapshot {
    pub state: MascotState,
    pub bubble: Option<SpeechBubble>,
    pub loading: bool,
    pub loading_started_at: Option<Instant>,
    pub shake_until: Option<Instant>,
    pub worried_drive: bool,
    pub happy_drive: bool,
    pub last_activity: Instant,
}

type Listener = Arc<dyn Fn(&MascotEvent) + Send + Sync>;

pub struct MascotController {
    picker: LinePicker,
    spicy: bool,
    state: MascotState,
    bubble: Option<SpeechBubble>,
    click_times: VecDeque<Instant>,
    loading_started_at: Option<Instant>,
    loading_slow_emitted: bool,
    shake_until: Option<Instant>,
    warned_drives: HashSet<String>,
    worried_drive: bool,
    happy_drive: bool,
    last_activity: Instant,
    listeners: Vec<Listener>,
}

impl MascotController {
    pub fn new(spicy: bool) -> Self {
        Self {
            picker: LinePicker::new(MascotLineBook::load(spicy)),
            spicy,
            state: MascotState::Idle,
            bubble: None,
            click_times: VecDeque::new(),
            loading_started_at: None,
            loading_slow_emitted: false,
            shake_until: None,
            warned_drives: HashSet::new(),
            worried_drive: false,
            happy_drive: false,
            last_activity: Instant::now(),
            listeners: Vec::new(),
        }
    }

    pub fn subscribe(&mut self, f: Listener) {
        self.listeners.push(f);
    }

    pub fn set_spicy(&mut self, spicy: bool) {
        if self.spicy != spicy {
            self.spicy = spicy;
            self.picker.set_book(MascotLineBook::load(spicy));
        }
    }

    pub fn reset_history(&mut self) {
        self.picker.reset_history();
        self.warned_drives.clear();
    }

    pub fn emit(&mut self, event: MascotEvent) {
        let now = Instant::now();
        if !matches!(event, MascotEvent::Idle) {
            self.last_activity = now;
            if self.state == MascotState::Sleepy {
                self.state = MascotState::Idle;
            }
        }
        match &event {
            MascotEvent::Click => {
                crate::mascot_sound::play(crate::mascot_sound::BellTrigger::Mascot);
                self.click_times.push_back(now);
                while self.click_times.front().is_some_and(|t| now.duration_since(*t) > Duration::from_secs(3)) {
                    self.click_times.pop_front();
                }
                if self.click_times.len() >= 5 {
                    self.click_times.clear();
                    self.emit(MascotEvent::RapidClick);
                    return;
                }
                self.state = MascotState::PocketRummage;
                let text = self.picker.pick(LineCategory::Click);
                self.show_bubble(text, None, false, now);
            }
            MascotEvent::RapidClick => {
                self.state = MascotState::Annoyed;
                self.shake_until = Some(now + Duration::from_millis(650));
                let text = self.picker.pick(LineCategory::RapidClick);
                self.show_bubble(text, None, true, now);
            }
            MascotEvent::Idle => {
                let text = self.picker.pick(LineCategory::Idle);
                self.show_bubble(text, None, false, now);
            }
            MascotEvent::ToggleOn { id } => {
                crate::mascot_sound::play(crate::mascot_sound::BellTrigger::Toggle);
                self.state = MascotState::Happy;
                let text = self.picker.pick_toggle(id, true);
                self.show_bubble(text, Some("gadget_on"), false, now);
            }
            MascotEvent::ToggleOff { id } => {
                crate::mascot_sound::play(crate::mascot_sound::BellTrigger::Toggle);
                self.state = MascotState::PocketRummage;
                let text = self.picker.pick_toggle(id, false);
                self.show_bubble(text, Some("gadget_off"), false, now);
            }
            MascotEvent::DriveFull { drive, pct } => {
                self.worried_drive = true;
                self.happy_drive = false;
                self.state = MascotState::Worried;
                if self.warned_drives.insert(drive.clone()) {
                    let raw = self.picker.pick(LineCategory::DriveFull);
                    let text = raw.replace("{drive}", drive).replace("{pct}", &pct.to_string());
                    self.show_bubble(text, None, true, now);
                }
            }
            MascotEvent::DriveEmpty { drive, pct } => {
                if !self.worried_drive {
                    self.happy_drive = true;
                    self.state = MascotState::Happy;
                }
                let raw = self.picker.pick(LineCategory::DriveEmpty);
                let text = raw.replace("{drive}", drive).replace("{pct}", &pct.to_string());
                self.show_bubble(text, None, false, now);
            }
            MascotEvent::Delete { permanent } => {
                self.state = if *permanent { MascotState::Worried } else { MascotState::ClickReact };
                self.show_bubble("par jo us na kata tha us ka koi jawab nhi".into(), None, *permanent, now);
            }
            MascotEvent::Cut => {
                self.state = MascotState::ClickReact;
                self.show_bubble("us na be be tjy ase he replace kia tha".into(), None, false, now);
            }
            MascotEvent::Copy => {
                self.state = MascotState::Happy;
                self.show_bubble("us na be ase he tjy option rakha tha".into(), None, false, now);
            }
            MascotEvent::Paste => {
                self.state = MascotState::ClickReact;
                self.show_bubble("kasam sa us ka Ex be ase he tare life ma paste ho ga".into(), None, false, now);
            }
            MascotEvent::Compress => {
                self.state = MascotState::PocketRummage;
                self.show_bubble("us na be tare feelings ase he compress ke theen".into(), None, false, now);
            }
            MascotEvent::Extract => {
                self.state = MascotState::Happy;
                self.show_bubble("us na tare feelings ka folder kabi extract nhi karna".into(), None, false, now);
            }
            MascotEvent::EmptyFolder => {
                self.state = MascotState::Idle;
                let text = self.picker.pick(LineCategory::EmptyFolder);
                self.show_bubble(text, None, false, now);
            }
            MascotEvent::LoadingStart => {
                self.loading_started_at = Some(now);
                self.loading_slow_emitted = false;
            }
            MascotEvent::LoadingSlow => {
                if !self.loading_slow_emitted {
                    self.loading_slow_emitted = true;
                    let text = self.picker.pick(LineCategory::LoadingSlow);
                    self.show_bubble(text, None, false, now);
                }
            }
            MascotEvent::LoadingEnd => {
                self.loading_started_at = None;
                self.loading_slow_emitted = false;
            }
            MascotEvent::Error { .. } => {
                self.state = MascotState::Worried;
                let text = self.picker.pick(LineCategory::Error);
                self.show_bubble(text, None, true, now);
            }
            MascotEvent::DestructiveWarn { .. } => {
                self.state = MascotState::Worried;
                self.show_bubble("par jo us na kata tha us ka koi jawab nhi".into(), None, true, now);
            }
            MascotEvent::UserActivity => {}
        }
        for listener in &self.listeners {
            listener(&event);
        }
    }

    fn show_bubble(&mut self, text: String, gadget_icon: Option<&'static str>, warning: bool, now: Instant) {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or(1);
        let wink_eye = if (nanos ^ (self.picker.rng.next_u64() as u32)) & 1 == 0 { 1 } else { 2 };
        self.bubble = Some(SpeechBubble {
            text,
            shown_at: now,
            duration: Duration::from_secs(5),
            gadget_icon,
            warning,
            wink_eye,
        });
    }

    pub fn snapshot(&mut self) -> MascotSnapshot {
        let now = Instant::now();
        if let Some(b) = &self.bubble {
            if now.duration_since(b.shown_at) >= b.duration {
                self.bubble = None;
                if matches!(self.state, MascotState::PocketRummage | MascotState::ClickReact | MascotState::Annoyed) {
                    self.state = if self.worried_drive {
                        MascotState::Worried
                    } else if self.happy_drive {
                        MascotState::Happy
                    } else {
                        MascotState::Idle
                    };
                }
            }
        }
        if self.loading_started_at.is_some_and(|s| now.duration_since(s) >= Duration::from_secs(3))
            && !self.loading_slow_emitted
        {
            self.emit(MascotEvent::LoadingSlow);
        }
        if now.duration_since(self.last_activity) >= Duration::from_secs(180) && self.loading_started_at.is_none() {
            self.state = MascotState::Sleepy;
        }
        MascotSnapshot {
            state: self.state,
            bubble: self.bubble.clone(),
            loading: self.loading_started_at.is_some(),
            loading_started_at: self.loading_started_at,
            shake_until: self.shake_until.filter(|u| *u > now),
            worried_drive: self.worried_drive,
            happy_drive: self.happy_drive,
            last_activity: self.last_activity,
        }
    }
}

static CONTROLLER: OnceLock<Mutex<MascotController>> = OnceLock::new();

pub fn controller() -> &'static Mutex<MascotController> {
    CONTROLLER.get_or_init(|| Mutex::new(MascotController::new(false)))
}

pub fn emit(event: MascotEvent) {
    controller().lock().emit(event);
}

pub fn snapshot() -> MascotSnapshot {
    controller().lock().snapshot()
}

pub fn set_spicy(spicy: bool) {
    controller().lock().set_spicy(spicy);
}

pub fn reset_history() {
    controller().lock().reset_history();
}

/// Evaluates drive usage and emits `DriveFull` (>90%) or updates `happy_drive` (<50%).
pub fn record_drive_usage(drive: &str, used_pct: u8) {
    let mut ctrl = controller().lock();
    if used_pct >= 90 {
        ctrl.emit(MascotEvent::DriveFull {
            drive: drive.to_string(),
            pct: used_pct,
        });
    } else if used_pct < 50 && !ctrl.worried_drive {
        ctrl.happy_drive = true;
        if ctrl.state == MascotState::Idle {
            ctrl.state = MascotState::Happy;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_immediate_repeats_across_shuffles() {
        let mut book = MascotLineBook::default();
        book.click = vec!["A".into(), "B".into(), "C".into()];
        let mut picker = LinePicker::with_seed(book, 42);
        let mut prev = String::new();
        for _ in 0..30 {
            let next = picker.pick(LineCategory::Click);
            assert_ne!(next, prev, "picker repeated line back-to-back");
            prev = next;
        }
    }

    #[test]
    fn fallback_when_pool_is_empty() {
        let mut book = MascotLineBook::default();
        book.click = vec!["Fallback click line".into()];
        let mut picker = LinePicker::with_seed(book, 7);
        assert_eq!(picker.pick(LineCategory::EmptyFolder), "Fallback click line");

        let mut completely_empty = LinePicker::with_seed(MascotLineBook::default(), 7);
        assert!(!completely_empty.pick(LineCategory::Click).is_empty());
    }

    #[test]
    fn rapid_click_triggers_annoyed_state() {
        let mut ctrl = MascotController::new(false);
        for _ in 0..5 {
            ctrl.emit(MascotEvent::Click);
        }
        assert_eq!(ctrl.state, MascotState::Annoyed);
        assert!(ctrl.shake_until.is_some());
    }

    #[test]
    fn per_toggle_lines_resolve_and_fallback() {
        let mut ctrl = MascotController::new(false);
        ctrl.emit(MascotEvent::ToggleOn { id: "dock".into() });
        let bubble = ctrl.bubble.as_ref().expect("toggle bubble");
        assert!(bubble.text.contains("Dock") || bubble.text.contains("taskbar"));

        ctrl.emit(MascotEvent::ToggleOff { id: "unknown_toggle".into() });
        assert!(ctrl.bubble.is_some());
    }

    #[test]
    fn drive_warning_fires_once_per_session_per_drive() {
        let mut ctrl = MascotController::new(false);
        ctrl.emit(MascotEvent::DriveFull { drive: "C:".into(), pct: 95 });
        assert!(ctrl.bubble.is_some());
        ctrl.bubble = None;
        ctrl.emit(MascotEvent::DriveFull { drive: "C:".into(), pct: 96 });
        assert!(ctrl.bubble.is_none(), "should warn only once per session per drive");
        ctrl.emit(MascotEvent::DriveFull { drive: "D:".into(), pct: 92 });
        assert!(ctrl.bubble.is_some(), "different drive should warn");
    }

    #[test]
    fn embedded_json_books_are_valid_and_seeded() {
        for spicy in [false, true] {
            let book = MascotLineBook::load(spicy);
            assert!(book.click.len() >= 15);
            assert!(book.idle.len() >= 15);
            assert!(book.toggle_on.len() >= 15);
            assert!(book.toggle_off.len() >= 15);
            assert!(book.drive_full.len() >= 15);
            assert!(book.drive_empty.len() >= 15);
            assert!(!book.delete.is_empty());
            assert!(book.empty_folder.len() >= 15);
            assert!(book.loading_slow.len() >= 15);
            assert!(book.error.len() >= 15);
            assert!(book.rapid_click.len() >= 15);
            assert!(book.per_toggle.contains_key("dock"));
            assert!(book.per_toggle.contains_key("hyperglass"));
        }
    }

    #[test]
    fn file_operation_lines_match_exact_prompts() {
        let mut ctrl = MascotController::new(false);
        ctrl.emit(MascotEvent::Delete { permanent: false });
        assert_eq!(ctrl.bubble.as_ref().unwrap().text, "par jo us na kata tha us ka koi jawab nhi");
        ctrl.emit(MascotEvent::Cut);
        assert_eq!(ctrl.bubble.as_ref().unwrap().text, "us na be be tjy ase he replace kia tha");
        ctrl.emit(MascotEvent::Copy);
        assert_eq!(ctrl.bubble.as_ref().unwrap().text, "us na be ase he tjy option rakha tha");
        ctrl.emit(MascotEvent::Paste);
        assert_eq!(ctrl.bubble.as_ref().unwrap().text, "kasam sa us ka Ex be ase he tare life ma paste ho ga");
        ctrl.emit(MascotEvent::Compress);
        assert_eq!(ctrl.bubble.as_ref().unwrap().text, "us na be tare feelings ase he compress ke theen");
        ctrl.emit(MascotEvent::Extract);
        assert_eq!(ctrl.bubble.as_ref().unwrap().text, "us na tare feelings ka folder kabi extract nhi karna");
        assert!(matches!(ctrl.bubble.as_ref().unwrap().wink_eye, 1 | 2));
    }
}
