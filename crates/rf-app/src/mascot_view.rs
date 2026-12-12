//! Floating draggable Doraemon-style mascot widget and cached SVG sprite renderer.
//!
//! Renders original stylized blue-robot-cat vector art via `resvg` into cached `RenderImage`
//! frames so idle CPU stays near 0%.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use gpui_kit::*;
use parking_lot::Mutex;

use crate::mascot::{MascotEvent, MascotState};
use crate::theme::Palette;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct SpriteKey {
    state: u8,
    prop_step: u8,
    bell_tilt: i8,
    dark: bool,
}

static SPRITE_CACHE: OnceLock<Mutex<HashMap<SpriteKey, Arc<RenderImage>>>> = OnceLock::new();

fn sprite_cache() -> &'static Mutex<HashMap<SpriteKey, Arc<RenderImage>>> {
    SPRITE_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn state_code(s: MascotState) -> u8 {
    match s {
        MascotState::Idle => 0,
        MascotState::Blink => 1,
        MascotState::ClickReact => 2,
        MascotState::Worried => 3,
        MascotState::Happy => 4,
        MascotState::Sleepy => 5,
        MascotState::Eating => 6,
        MascotState::PocketRummage => 7,
        MascotState::Annoyed => 8,
    }
}

/// Returns true if the OS prefers reduced motion (`SPI_GETCLIENTAREAANIMATION == FALSE`).
pub fn os_prefers_reduced_motion() -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::UI::WindowsAndMessaging::{
            SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
        };
        let mut enabled: i32 = 1;
        let ok = unsafe {
            SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                Some(&mut enabled as *mut i32 as *mut std::ffi::c_void),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            )
        };
        if ok.is_ok() {
            return enabled == 0;
        }
    }
    false
}

/// Builds an original stylized blue-robot-cat SVG for the given state.
pub fn build_mascot_svg(state: MascotState, prop_step: u8, bell_tilt: i8, dark: bool) -> String {
    let body = if dark { "#2B9AE8" } else { "#0088DB" };
    let body_hi = if dark { "#52B5F7" } else { "#2CA6F0" };
    let ink = "#151D28";
    let white = "#FAFBFD";
    let collar = "#D92638";
    let bell = "#F6C445";
    let nose = if state == MascotState::Worried { "#FF3B4E" } else { "#E31B2D" };

    let eyes = match state {
        MascotState::Blink | MascotState::Sleepy => {
            r##"<path d="M 38 45 Q 44 50 50 45" fill="none" stroke="#151D28" stroke-width="2.6" stroke-linecap="round"/>
               <path d="M 70 45 Q 76 50 82 45" fill="none" stroke="#151D28" stroke-width="2.6" stroke-linecap="round"/>"##
        }
        MascotState::Happy | MascotState::Eating => {
            r##"<path d="M 38 46 Q 44 39 50 46" fill="none" stroke="#151D28" stroke-width="2.6" stroke-linecap="round"/>
               <path d="M 70 46 Q 76 39 82 46" fill="none" stroke="#151D28" stroke-width="2.6" stroke-linecap="round"/>"##
        }
        MascotState::Annoyed => {
            r##"<path d="M 37 41 L 49 46 L 37 50" fill="none" stroke="#151D28" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"/>
               <path d="M 83 41 L 71 46 L 83 50" fill="none" stroke="#151D28" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"/>"##
        }
        MascotState::ClickReact => {
            r##"<ellipse cx="45" cy="44" rx="7.5" ry="9" fill="#FAFBFD" stroke="#151D28" stroke-width="2"/>
               <ellipse cx="75" cy="44" rx="7.5" ry="9" fill="#FAFBFD" stroke="#151D28" stroke-width="2"/>
               <circle cx="46" cy="44" r="3.4" fill="#151D28"/>
               <circle cx="74" cy="44" r="3.4" fill="#151D28"/>
               <circle cx="47.5" cy="42.5" r="1.2" fill="#FFFFFF"/>
               <circle cx="75.5" cy="42.5" r="1.2" fill="#FFFFFF"/>"##
        }
        _ => {
            r##"<ellipse cx="45" cy="45" rx="6.8" ry="8.2" fill="#FAFBFD" stroke="#151D28" stroke-width="2"/>
               <ellipse cx="75" cy="45" rx="6.8" ry="8.2" fill="#FAFBFD" stroke="#151D28" stroke-width="2"/>
               <circle cx="46.5" cy="45.5" r="2.8" fill="#151D28"/>
               <circle cx="73.5" cy="45.5" r="2.8" fill="#151D28"/>
               <circle cx="47.5" cy="44" r="1" fill="#FFFFFF"/>
               <circle cx="74.5" cy="44" r="1" fill="#FFFFFF"/>"##
        }
    };

    let mouth = match state {
        MascotState::Happy | MascotState::ClickReact => {
            r##"<path d="M 42 62 Q 60 76 78 62" fill="none" stroke="#151D28" stroke-width="2.3" stroke-linecap="round"/>"##
        }
        MascotState::Worried | MascotState::Annoyed => {
            r##"<path d="M 44 68 Q 60 60 76 68" fill="none" stroke="#151D28" stroke-width="2.3" stroke-linecap="round"/>"##
        }
        MascotState::Sleepy => {
            r##"<circle cx="60" cy="65" r="3" fill="#151D28"/>"##
        }
        MascotState::Eating => {
            r##"<circle cx="60" cy="65" r="5" fill="#D95380" stroke="#151D28" stroke-width="2"/>
               <circle cx="80" cy="68" r="7" fill="#C97B36" stroke="#151D28" stroke-width="1.8"/>"##
        }
        _ => {
            r##"<path d="M 44 63 Q 60 71 76 63" fill="none" stroke="#151D28" stroke-width="2.2" stroke-linecap="round"/>"##
        }
    };

    let extra = match state {
        MascotState::Worried => {
            r##"<path d="M 92 34 Q 96 42 92 46 Q 88 42 92 34 Z" fill="#6EC6FF" stroke="#151D28" stroke-width="1.4"/>"##
        }
        MascotState::Sleepy => {
            r##"<text x="86" y="28" font-family="Segoe UI, sans-serif" font-size="11" font-weight="bold" fill="#7EC8FF">z</text>
               <text x="95" y="20" font-family="Segoe UI, sans-serif" font-size="13" font-weight="bold" fill="#7EC8FF">Z</text>"##
        }
        MascotState::PocketRummage => {
            r##"<ellipse cx="48" cy="96" rx="7" ry="6" fill="#FAFBFD" stroke="#151D28" stroke-width="2"/>"##
        }
        _ => "",
    };

    let propeller = if prop_step > 0 {
        let rx = match prop_step % 4 {
            1 => 20,
            2 => 6,
            3 => 20,
            _ => 26,
        };
        format!(
            r##"<rect x="58.5" y="9" width="3" height="10" rx="1.5" fill="#E5A317" stroke="{ink}" stroke-width="1.4"/>
               <ellipse cx="60" cy="9" rx="{rx}" ry="3.2" fill="#F6C445" stroke="{ink}" stroke-width="1.6"/>"##
        )
    } else {
        String::new()
    };

    let bell_dx = bell_tilt as i32 * 2;
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 124">
  {propeller}
  <!-- Body -->
  <path d="M 32 76 C 24 88 26 112 36 116 L 84 116 C 94 112 96 88 88 76 Z" fill="{body}" stroke="{ink}" stroke-width="2.5" stroke-linejoin="round"/>
  <!-- Belly + 4D Pocket -->
  <ellipse cx="60" cy="94" rx="22" ry="18" fill="{white}" stroke="{ink}" stroke-width="2"/>
  <path d="M 43 93 A 17 15 0 0 0 77 93 Z" fill="#FFFFFF" stroke="{ink}" stroke-width="2"/>
  <!-- Left & Right Paws -->
  <circle cx="24" cy="90" r="7.5" fill="{white}" stroke="{ink}" stroke-width="2.2"/>
  <circle cx="96" cy="90" r="7.5" fill="{white}" stroke="{ink}" stroke-width="2.2"/>
  <!-- Head -->
  <circle cx="60" cy="48" r="31" fill="{body}" stroke="{ink}" stroke-width="2.6"/>
  <path d="M 40 24 A 24 24 0 0 1 78 22" fill="none" stroke="{body_hi}" stroke-width="3" stroke-linecap="round" opacity="0.65"/>
  <!-- Face Mask -->
  <ellipse cx="60" cy="54" rx="25" ry="21" fill="{white}" stroke="{ink}" stroke-width="2"/>
  {eyes}
  <!-- Whiskers -->
  <line x1="25" y1="49" x2="39" y2="52" stroke="{ink}" stroke-width="1.7" stroke-linecap="round"/>
  <line x1="24" y1="56" x2="38" y2="56" stroke="{ink}" stroke-width="1.7" stroke-linecap="round"/>
  <line x1="26" y1="63" x2="39" y2="60" stroke="{ink}" stroke-width="1.7" stroke-linecap="round"/>
  <line x1="95" y1="49" x2="81" y2="52" stroke="{ink}" stroke-width="1.7" stroke-linecap="round"/>
  <line x1="96" y1="56" x2="82" y2="56" stroke="{ink}" stroke-width="1.7" stroke-linecap="round"/>
  <line x1="94" y1="63" x2="81" y2="60" stroke="{ink}" stroke-width="1.7" stroke-linecap="round"/>
  <!-- Nose + Bridge -->
  <line x1="60" y1="55" x2="60" y2="64" stroke="{ink}" stroke-width="2"/>
  <circle cx="60" cy="51" r="4.8" fill="{nose}" stroke="{ink}" stroke-width="1.8"/>
  <circle cx="58.5" cy="49.5" r="1.4" fill="#FFFFFF" opacity="0.85"/>
  {mouth}
  <!-- Collar & Bell -->
  <rect x="33" y="72" width="54" height="7" rx="3.5" fill="{collar}" stroke="{ink}" stroke-width="2"/>
  <g transform="translate({bell_dx}, 0)">
    <circle cx="60" cy="80" r="6.2" fill="{bell}" stroke="{ink}" stroke-width="2"/>
    <line x1="55.5" y1="79" x2="64.5" y2="79" stroke="{ink}" stroke-width="1.5"/>
    <circle cx="60" cy="82.5" r="1.3" fill="{ink}"/>
  </g>
  {extra}
</svg>"##
    )
}

fn sprite_image(state: MascotState, prop_step: u8, bell_tilt: i8, dark: bool) -> Option<Arc<RenderImage>> {
    let key = SpriteKey {
        state: state_code(state),
        prop_step,
        bell_tilt,
        dark,
    };
    if let Some(img) = sprite_cache().lock().get(&key).cloned() {
        return Some(img);
    }
    let svg = build_mascot_svg(state, prop_step, bell_tilt, dark);
    let tree = resvg::usvg::Tree::from_data(svg.as_bytes(), &resvg::usvg::Options::default()).ok()?;
    let px = 144u32;
    let size = tree.size();
    let scale = px as f32 / size.height().max(1.0);
    let w = (size.width() * scale).ceil().max(1.0) as u32;
    let mut pix = resvg::tiny_skia::Pixmap::new(w, px)?;
    resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(scale, scale), &mut pix.as_mut());
    let mut data = pix.take();
    for c in data.chunks_exact_mut(4) {
        let a = c[3] as u32;
        if a > 0 && a < 255 {
            for ch in &mut c[..3] {
                *ch = ((*ch as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
        c.swap(0, 2);
    }
    let buf = image::RgbaImage::from_raw(w, px, data)?;
    let img = Arc::new(RenderImage::new(vec![image::Frame::new(buf)]));
    sprite_cache().lock().insert(key, img.clone());
    Some(img)
}

/// Per-window floating position and animation timers for the mascot widget.
pub struct MascotUiState {
    pub offset_x: f32,
    pub offset_y: f32,
    dragging: bool,
    drag_start: Point<Pixels>,
    drag_origin: (f32, f32),
    moved_on_drag: bool,
    blink_until: Option<Instant>,
    next_blink: Instant,
    wiggle_until: Option<Instant>,
    next_wiggle: Instant,
    next_idle_line: Instant,
    ticker_started: bool,
}

impl Default for MascotUiState {
    fn default() -> Self {
        let now = Instant::now();
        Self {
            offset_x: 0.0,
            offset_y: 0.0,
            dragging: false,
            drag_start: Point::default(),
            drag_origin: (0.0, 0.0),
            moved_on_drag: false,
            blink_until: None,
            next_blink: now + Duration::from_secs(4),
            wiggle_until: None,
            next_wiggle: now + Duration::from_secs(26),
            next_idle_line: now + Duration::from_secs(45),
            ticker_started: false,
        }
    }
}

impl MascotUiState {
    fn pseudo_range(min_s: u64, max_s: u64) -> Duration {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos() as u64)
            .unwrap_or(17);
        let span = (max_s - min_s).max(1);
        Duration::from_secs(min_s + (nanos % (span + 1)))
    }

    fn advance_timers(&mut self, reduce_motion: bool) -> (bool, i8) {
        let now = Instant::now();
        let blinking = if reduce_motion {
            false
        } else if let Some(until) = self.blink_until {
            if now < until {
                true
            } else {
                self.blink_until = None;
                self.next_blink = now + Self::pseudo_range(3, 6);
                false
            }
        } else if now >= self.next_blink {
            self.blink_until = Some(now + Duration::from_millis(160));
            true
        } else {
            false
        };

        let bell_tilt = if reduce_motion {
            0
        } else if let Some(until) = self.wiggle_until {
            if now < until {
                let ms = (until - now).as_millis() as i32;
                if (ms / 90) % 2 == 0 { 1 } else { -1 }
            } else {
                self.wiggle_until = None;
                self.next_wiggle = now + Self::pseudo_range(20, 40);
                0
            }
        } else if now >= self.next_wiggle {
            self.wiggle_until = Some(now + Duration::from_millis(450));
            1
        } else {
            0
        };

        if now >= self.next_idle_line {
            self.next_idle_line = now + Self::pseudo_range(40, 75);
        }
        (blinking, bell_tilt)
    }

    pub fn on_mouse_down(&mut self, pos: Point<Pixels>) {
        self.dragging = true;
        self.drag_start = pos;
        self.drag_origin = (self.offset_x, self.offset_y);
        self.moved_on_drag = false;
    }

    pub fn on_mouse_move(&mut self, pos: Point<Pixels>) -> bool {
        if !self.dragging {
            return false;
        }
        let dx = f32::from(self.drag_start.x - pos.x);
        let dy = f32::from(self.drag_start.y - pos.y);
        if dx.abs() > 4.0 || dy.abs() > 4.0 {
            self.moved_on_drag = true;
        }
        if self.moved_on_drag {
            self.offset_x = (self.drag_origin.0 + dx).clamp(0.0, 900.0);
            self.offset_y = (self.drag_origin.1 + dy).clamp(0.0, 600.0);
            return true;
        }
        false
    }

    pub fn on_mouse_up(&mut self) -> bool {
        let was_click = self.dragging && !self.moved_on_drag;
        self.dragging = false;
        self.moved_on_drag = false;
        was_click
    }
}

/// Implemented by `Workspace` so `mascot_view` can handle drag and click natively.
pub trait MascotHost: Sized + Render + 'static {
    fn mascot_ui(&mut self) -> &mut MascotUiState;
}

/// Ensures a lightweight periodic refresh when the mascot is animating (bubble typewriter,
/// loading propeller, shake, blink, or idle sleep check).
pub fn ensure_ticker<V: MascotHost>(ui: &mut MascotUiState, cx: &mut Context<V>) {
    if ui.ticker_started {
        return;
    }
    ui.ticker_started = true;
    cx.spawn(async move |this, cx| {
        loop {
            let snap = crate::mascot::snapshot();
            let active = snap.bubble.is_some() || snap.loading || snap.shake_until.is_some();
            let sleep_ms = if active { 65 } else { 1500 };
            cx.background_executor().timer(Duration::from_millis(sleep_ms)).await;
            let ok = this.update(cx, |_, cx| cx.notify()).is_ok();
            if !ok {
                break;
            }
        }
    })
    .detach();
}

/// Renders the floating mascot widget + typewriter speech bubble docked bottom-right.
pub fn render_overlay<V: MascotHost>(
    host: &mut V,
    p: &Palette,
    visible: bool,
    reduce_motion_setting: bool,
    cx: &mut Context<V>,
) -> Option<AnyElement> {
    if !visible {
        return None;
    }
    ensure_ticker(host.mascot_ui(), cx);
    let reduce_motion = reduce_motion_setting || os_prefers_reduced_motion();
    let snap = crate::mascot::snapshot();
    let (blinking, bell_tilt, offset_x, offset_y) = {
        let ui = host.mascot_ui();
        let (bl, bt) = ui.advance_timers(reduce_motion);
        (bl, bt, ui.offset_x, ui.offset_y)
    };

    let effective_state = if blinking && matches!(snap.state, MascotState::Idle | MascotState::Happy) {
        MascotState::Blink
    } else {
        snap.state
    };

    let prop_step = if snap.loading {
        if reduce_motion {
            1
        } else {
            let ms = snap
                .loading_started_at
                .map(|s| s.elapsed().as_millis() as u64)
                .unwrap_or(0);
            ((ms / 80) % 4) as u8 + 1
        }
    } else {
        0
    };

    let shake_dx = if !reduce_motion {
        if let Some(until) = snap.shake_until {
            let ms = (until - Instant::now()).as_millis() as i32;
            if (ms / 60) % 2 == 0 { 5.0 } else { -5.0 }
        } else {
            0.0
        }
    } else {
        0.0
    };

    let sprite = sprite_image(effective_state, prop_step, bell_tilt, p.dark)?;
    let bubble_el = snap.bubble.as_ref().map(|b| {
        let total_chars = b.text.chars().count();
        let shown = if reduce_motion {
            total_chars
        } else {
            let elapsed = b.shown_at.elapsed().as_secs_f32();
            ((elapsed * 48.0) as usize).clamp(1, total_chars.max(1))
        };
        let visible_text: String = b.text.chars().take(shown).collect();
        let border_col = if b.warning { p.danger } else { p.accent };
        let gadget_badge = b.gadget_icon.map(|g| {
            let label = if g == "gadget_on" { "4D Gadget ON" } else { "4D Gadget OFF" };
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.accent)
                .mb_1()
                .child(label)
        });
        div()
            .max_w(px(260.))
            .px_3()
            .py_2()
            .rounded(px(12.))
            .bg(p.card_bg)
            .border_1()
            .border_color(border_col)
            .shadow_md()
            .text_xs()
            .text_color(p.text)
            .children(gadget_badge)
            .child(visible_text)
    });

    let right_px = (16.0 + offset_x - shake_dx).max(4.0);
    let bottom_px = (16.0 + offset_y).max(4.0);

    Some(
        div()
            .flex()
            .flex_col()
            .id("doremon-mascot-dock")
            .absolute()
            .right(px(right_px))
            .bottom(px(bottom_px))
            .items_end()
            .gap_2()
            .children(bubble_el)
            .child(
                div()
                    .id("doremon-mascot-widget")
                    .w(px(74.))
                    .h(px(76.))
                    .cursor_pointer()
                    .rounded(px(14.))
                    .hover(|s| s.bg(p.hover))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this: &mut V, ev: &MouseDownEvent, _, cx| {
                            this.mascot_ui().on_mouse_down(ev.position);
                            cx.stop_propagation();
                        }),
                    )
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|this: &mut V, _, _, cx| {
                            if this.mascot_ui().on_mouse_up() {
                                crate::mascot::emit(MascotEvent::Click);
                            }
                            cx.notify();
                        }),
                    )
                    .child(img(ImageSource::Render(sprite)).w(px(72.)).h(px(74.)).object_fit(ObjectFit::Contain)),
            )
            .into_any_element(),
    )
}
