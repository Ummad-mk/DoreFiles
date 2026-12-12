//! Floating draggable Doraemon mascot widget using pixel-accurate PNG sprites
//! derived from the reference artwork, with random single-eye wink on speech,
//! random 1-hand wave, and a spinning bamboo-copter overlay while loading.

use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use gpui_kit::*;

use crate::mascot::{MascotEvent, MascotState};
use crate::theme::Palette;

const PNG_IDLE: &[u8] = include_bytes!("../assets/mascot_idle.png");
const PNG_WINK_LEFT: &[u8] = include_bytes!("../assets/mascot_wink_left.png");
const PNG_WINK_RIGHT: &[u8] = include_bytes!("../assets/mascot_wink_right.png");
const PNG_WAVE: &[u8] = include_bytes!("../assets/mascot_wave.png");
const PNG_SLEEPY: &[u8] = include_bytes!("../assets/mascot_sleepy.png");

struct SpritePack {
    idle: Arc<RenderImage>,
    wink_left: Arc<RenderImage>,
    wink_right: Arc<RenderImage>,
    wave: Arc<RenderImage>,
    sleepy: Arc<RenderImage>,
}

static PACK: OnceLock<Option<SpritePack>> = OnceLock::new();

fn decode_png(bytes: &[u8]) -> Option<Arc<RenderImage>> {
    let mut img = image::load_from_memory(bytes).ok()?.into_rgba8();
    // GPUI RenderImage expects BGRA pixels.
    for px in img.chunks_exact_mut(4) {
        px.swap(0, 2);
    }
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(img)])))
}

fn sprites() -> Option<&'static SpritePack> {
    PACK.get_or_init(|| {
        Some(SpritePack {
            idle: decode_png(PNG_IDLE)?,
            wink_left: decode_png(PNG_WINK_LEFT)?,
            wink_right: decode_png(PNG_WINK_RIGHT)?,
            wave: decode_png(PNG_WAVE)?,
            sleepy: decode_png(PNG_SLEEPY)?,
        })
    })
    .as_ref()
}

fn propeller_overlay(prop_step: u8) -> Option<Arc<RenderImage>> {
    if prop_step == 0 {
        return None;
    }
    let rx = match prop_step % 4 {
        1 => 18,
        2 => 5,
        3 => 18,
        _ => 24,
    };
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 60 22">
  <rect x="28.5" y="7" width="3" height="14" rx="1.5" fill="#E5A317" stroke="#151D28" stroke-width="1.4"/>
  <ellipse cx="30" cy="7" rx="{rx}" ry="3.2" fill="#F6C445" stroke="#151D28" stroke-width="1.6"/>
</svg>"##
    );
    let tree = resvg::usvg::Tree::from_data(svg.as_bytes(), &resvg::usvg::Options::default()).ok()?;
    let mut pix = resvg::tiny_skia::Pixmap::new(60, 22)?;
    resvg::render(&tree, resvg::tiny_skia::Transform::identity(), &mut pix.as_mut());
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
    let buf = image::RgbaImage::from_raw(60, 22, data)?;
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(buf)])))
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

/// Per-window floating position and animation timers for the mascot widget.
pub struct MascotUiState {
    pub offset_x: f32,
    pub offset_y: f32,
    dragging: bool,
    drag_start: Point<Pixels>,
    drag_origin: (f32, f32),
    moved_on_drag: bool,
    blink_until: Option<Instant>,
    blink_eye: u8,
    next_blink: Instant,
    wave_until: Option<Instant>,
    next_wave: Instant,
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
            blink_eye: 1,
            next_blink: now + Duration::from_secs(4),
            wave_until: None,
            next_wave: now + Duration::from_secs(7),
            ticker_started: false,
        }
    }
}

impl MascotUiState {
    fn pseudo_range(min_s: u64, max_s: u64) -> (Duration, u64) {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos() as u64)
            .unwrap_or(17);
        let span = (max_s - min_s).max(1);
        (Duration::from_secs(min_s + (nanos % (span + 1))), nanos)
    }

    fn advance_timers(&mut self, reduce_motion: bool) -> (u8, bool) {
        let now = Instant::now();
        let idle_wink = if reduce_motion {
            0
        } else if let Some(until) = self.blink_until {
            if now < until {
                self.blink_eye
            } else {
                self.blink_until = None;
                let (d, _) = Self::pseudo_range(3, 6);
                self.next_blink = now + d;
                0
            }
        } else if now >= self.next_blink {
            let (_, nanos) = Self::pseudo_range(3, 6);
            self.blink_eye = if nanos & 1 == 0 { 1 } else { 2 };
            self.blink_until = Some(now + Duration::from_millis(220));
            self.blink_eye
        } else {
            0
        };

        let waving = if reduce_motion {
            false
        } else if let Some(until) = self.wave_until {
            if now < until {
                let ms = (until - now).as_millis() as i32;
                (ms / 160) % 2 == 0
            } else {
                self.wave_until = None;
                let (d, _) = Self::pseudo_range(6, 14);
                self.next_wave = now + d;
                false
            }
        } else if now >= self.next_wave {
            self.wave_until = Some(now + Duration::from_millis(650));
            true
        } else {
            false
        };

        (idle_wink, waving)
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

/// Ensures a lightweight periodic refresh when the mascot is animating.
pub fn ensure_ticker<V: MascotHost>(ui: &mut MascotUiState, cx: &mut Context<V>) {
    if ui.ticker_started {
        return;
    }
    ui.ticker_started = true;
    cx.spawn(async move |this, cx| {
        loop {
            let snap = crate::mascot::snapshot();
            let active = snap.bubble.is_some() || snap.loading || snap.shake_until.is_some();
            let sleep_ms = if active { 65 } else { 800 };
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
    let (idle_wink, waving, offset_x, offset_y) = {
        let ui = host.mascot_ui();
        let (iw, wv) = ui.advance_timers(reduce_motion);
        (iw, wv, ui.offset_x, ui.offset_y)
    };

    let pack = sprites()?;

    // Whenever Doremon says anything, randomly wink one of his 2 eyes for 450ms.
    let speech_wink = snap
        .bubble
        .as_ref()
        .filter(|b| !reduce_motion && b.shown_at.elapsed() < Duration::from_millis(450))
        .map(|b| b.wink_eye)
        .unwrap_or(0);

    let active_wink = if speech_wink != 0 { speech_wink } else { idle_wink };

    let sprite = if snap.state == MascotState::Sleepy {
        pack.sleepy.clone()
    } else if active_wink == 1 {
        pack.wink_left.clone()
    } else if active_wink == 2 {
        pack.wink_right.clone()
    } else if waving {
        pack.wave.clone()
    } else {
        pack.idle.clone()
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
    let prop_img = propeller_overlay(prop_step);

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
                    .relative()
                    .w(px(86.))
                    .h(px(88.))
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
                    .children(prop_img.map(|prop| {
                        div()
                            .absolute()
                            .top(px(-10.))
                            .left(px(18.))
                            .w(px(50.))
                            .h(px(18.))
                            .child(img(ImageSource::Render(prop)).size_full().object_fit(ObjectFit::Contain))
                    }))
                    .child(img(ImageSource::Render(sprite)).w(px(84.)).h(px(86.)).object_fit(ObjectFit::Contain)),
            )
            .into_any_element(),
    )
}
