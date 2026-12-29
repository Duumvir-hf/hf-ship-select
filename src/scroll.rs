//! Pre-campaign ship selection scroll bar.
//!
//! The preselect screen (`SCR_PRESELECT`) scrolls its card grid through the map camera's
//! `TARGET_SCREEN_Y`. While the screen is up, this module overlays a native `Slider` on the right
//! edge (same assets and drag behaviour as the editor's ship-loading list scroll bar) and maps its
//! value to the camera target in row steps. Vanilla panning (edge/keyboard) still works both ways:
//! moving the camera updates the slider, moving the slider moves the camera.

use std::sync::{LazyLock, Mutex, MutexGuard};

use patchy::{ReturnType, Trampoline};

use crate::{config, folders, mem, ui};

/// `Scene_UpdateLevelScript`, `SCR_PRESELECT` state 1: `CALL Gui_CreateBlackOverlay` runs every
/// frame while the preselect screen is shown.
pub(crate) const SITE: usize = 0x1_402b_1d2e;
pub(crate) const STOLEN: [u8; 5] = [0xe8, 0x8d, 0x22, 0xf6, 0xff];
pub(crate) const CONTINUATION: usize = 0x1_402b_1d33;
/// Original call target of `STOLEN`.
const OVERLAY_CALL: usize = 0x1_4021_3fc0;

const _: () = assert!(SITE == 0x1402b1d2e);
const _: () = assert!(CONTINUATION == 0x1402b1d33);

/// `TARGET_SCREEN_Y`: the map camera vertical target.
const TARGET_SCREEN_Y: usize = 0x1_4807_5cec;
/// Input-device vector begin pointer; the first record is the mouse, wheel at `+0x90`.
const INPUT_DEVICES_BEGIN: usize = 0x1_439e_9388;

/// Our slider's identifier (must not start with `PRESELECT`, which the game destroys by prefix).
pub(crate) const SLIDER_NAME: &[u8] = b"HF_SHIP_SELECT_SCROLLBAR\0";
const DONE_NAME: &[u8] = b"PRESELECT_DONE\0";
const HINT_NAME: &[u8] = b"PRESELECT_SCROLL\0";

/// Screen-space placement in the virtual 1920x1080 frame (centre origin, y down): the right margin
/// between the card grid (right edge ~x=1802) and the screen edge, below the caption art.
pub(crate) const SLIDER_X: f32 = 882.0;
pub(crate) const SLIDER_Y: f32 = 60.0;
pub(crate) const SLIDER_WIDTH: f32 = 15.0;
pub(crate) const SLIDER_HEIGHT: f32 = 820.0;

/// Card rows that fit in the grid viewport; the slider's maximum is `rows - VISIBLE_ROWS`.
pub(crate) const VISIBLE_ROWS: usize = 3;
/// World-space distance between two card rows (`Preselect_BuildShipCardScreen`: `y += 35.71425`).
pub(crate) const ROW_STEP_WORLD: f32 = 35.714_25;

pub(crate) fn trampoline() -> Trampoline {
    let mut trampoline = Trampoline::new();

    // Mid-function call site: Scene_UpdateLevelScript keeps RSP 16-byte aligned for the call, so
    // `preserved_call` needs no padding. It preserves the args staged for Gui_CreateBlackOverlay
    // (RDX, XMM0/XMM2 and the stack arguments).
    trampoline.preserved_call(on_tick as *const (), &[], &[], ReturnType::None);
    trampoline.absolute_call(OVERLAY_CALL as *const ());
    trampoline.relative_jump(CONTINUATION);
    trampoline
}

#[derive(Default)]
struct State {
    slider: usize,
    last_value: f32,
    last_target: f32,
    cards: usize,
    max_top: f32,
    hidden_hint: usize,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(|| Mutex::new(State::default()));
static PANICKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|poison| poison.into_inner())
}

unsafe extern "C" fn on_tick() {
    let result = std::panic::catch_unwind(|| {
        // SAFETY: the hook only runs on the game thread inside the preselect screen state.
        unsafe { tick() };
    });
    if result.is_err() && !PANICKED.swap(true, std::sync::atomic::Ordering::Relaxed) {
        log::error!("hf_ship_select: preselect tick hook panicked; scrollbar stops");
    }
}

/// Maximum slider value (top row index) for `rows` card rows.
pub(crate) fn max_top_for_rows(rows: usize) -> f32 {
    rows.saturating_sub(VISIBLE_ROWS) as f32
}

/// Camera target for a slider value.
pub(crate) fn target_for_value(value: f32) -> f32 {
    value * ROW_STEP_WORLD
}

/// Slider value for a camera target.
pub(crate) fn value_for_target(target: f32, max_top: f32) -> f32 {
    (target / ROW_STEP_WORLD).clamp(0.0, max_top.max(0.0))
}

unsafe fn read_wheel() -> f32 {
    let device = mem::pointer(INPUT_DEVICES_BEGIN);
    if device == 0 || !mem::readable(device + 0x90, 4) {
        return 0.0;
    }
    // SAFETY: the mouse input record's wheel accumulator was just proved readable.
    unsafe { mem::read::<f32>(device + 0x90) }
}

unsafe fn tick() {
    // Leave everything untouched on other screens; clear our cached pointer so the next entry
    // builds a fresh slider.
    if ui::find(DONE_NAME) == 0 {
        folders::on_screen_closed();
        let mut state = state();
        if state.slider != 0 {
            if config::verbose() {
                log::info!("hf_ship_select: preselect screen closed; scrollbar cache cleared");
            }
            *state = State::default();
        }
        return;
    }

    // Keep the sub-folder cards in sync before counting the visible grid tiles.
    folders::tick();
    let cards = folders::tile_count();
    if cards == 0 {
        return;
    }
    let rows = cards.div_ceil(3);
    let max_top = max_top_for_rows(rows);

    let mut state = state();
    let cached = state.slider;
    let cached_valid = ui::slider_ok(cached, SLIDER_NAME) && ui::find(SLIDER_NAME) == cached;

    if !cached_valid {
        // SAFETY: game thread, preselect level root alive, TARGET_SCREEN_Y readable.
        let target = unsafe { mem::read::<f32>(TARGET_SCREEN_Y) };
        let initial = value_for_target(target, max_top);
        let Some(slider) = (unsafe {
            ui::build_slider(
                SLIDER_NAME,
                SLIDER_X,
                SLIDER_Y,
                SLIDER_WIDTH,
                SLIDER_HEIGHT,
                max_top,
                initial,
            )
        }) else {
            *state = State::default();
            return;
        };
        let initial_target = target_for_value(initial);
        // SAFETY: game thread, TARGET_SCREEN_Y writable.
        unsafe { mem::write::<f32>(TARGET_SCREEN_Y, initial_target) };
        state.slider = slider;
        state.last_value = initial;
        state.last_target = initial_target;
        state.cards = cards;
        state.max_top = max_top;
        state.hidden_hint = 0;
        log::info!(
            "hf_ship_select: preselect scrollbar ready (cards={cards}, rows={rows}, max_top={max_top:.0}, value={initial:.2}, slider={slider:#x})"
        );
    } else if state.cards != cards || state.max_top != max_top {
        ui::slider_set_range(cached, max_top);
        let value = ui::slider_value(cached).clamp(0.0, max_top);
        ui::slider_set_value(cached, value);
        let target = target_for_value(value);
        // SAFETY: game thread, TARGET_SCREEN_Y writable.
        unsafe { mem::write::<f32>(TARGET_SCREEN_Y, target) };
        state.last_value = value;
        state.last_target = target;
        log::info!(
            "hf_ship_select: preselect scrollbar range updated (cards={cards}, rows={rows}, max_top={max_top:.0}, value={value:.2})"
        );
        state.cards = cards;
        state.max_top = max_top;
    }

    let slider = state.slider;
    if slider == 0 {
        return;
    }

    // Folder navigation changed the visible grid: start the new view at its top row.
    if folders::take_view_reset() {
        ui::slider_set_value(slider, 0.0);
        // SAFETY: game thread, TARGET_SCREEN_Y writable.
        unsafe { mem::write::<f32>(TARGET_SCREEN_Y, 0.0) };
        state.last_value = 0.0;
        state.last_target = 0.0;
        if config::verbose() {
            log::info!(
                "hf_ship_select: folder view changed; scroll reset to row 0 (tiles={cards}, max_top={max_top:.0})"
            );
        }
    }

    // Hide the vanilla "scroll down/up" text art now that a real scroll bar sits there.
    let hint = ui::find(HINT_NAME);
    if hint != 0 {
        ui::hide(hint);
        if state.hidden_hint != hint {
            state.hidden_hint = hint;
            if config::verbose() {
                log::info!("hf_ship_select: hid vanilla PRESELECT_SCROLL hint {hint:#x}");
            }
        }
    }

    let mut value = ui::slider_value(slider);
    let mut target = unsafe { mem::read::<f32>(TARGET_SCREEN_Y) };

    // Mouse wheel scrolls one row per notch (up = toward the top of the list).
    let wheel = unsafe { read_wheel() };
    if wheel != 0.0 {
        let next = (value - wheel).clamp(0.0, max_top);
        if next != value {
            ui::slider_set_value(slider, next);
            value = next;
            target = target_for_value(next);
            unsafe { mem::write::<f32>(TARGET_SCREEN_Y, target) };
            state.last_value = next;
            state.last_target = target;
            if config::verbose() {
                log::info!("hf_ship_select: wheel {wheel:+.2} -> row {next:.2}");
            }
        }
    }

    if (value - state.last_value).abs() > 1e-4 {
        // The user dragged the slider: move the camera with it.
        let clamped = value.clamp(0.0, max_top);
        if clamped != value {
            ui::slider_set_value(slider, clamped);
            value = clamped;
        }
        target = target_for_value(value);
        // SAFETY: game thread, TARGET_SCREEN_Y writable.
        unsafe { mem::write::<f32>(TARGET_SCREEN_Y, target) };
        if config::verbose() {
            log::info!("hf_ship_select: slider -> row {value:.2}, camera target {target:.2}");
        }
        state.last_value = value;
        state.last_target = target;
    } else if (target - state.last_target).abs() > 0.01 {
        // Something else moved the camera (vanilla edge/keyboard pan): clamp to our range and
        // mirror it on the slider.
        let clamped_target = target.clamp(0.0, target_for_value(max_top));
        if (clamped_target - target).abs() > 1e-4 {
            // SAFETY: game thread, TARGET_SCREEN_Y writable.
            unsafe { mem::write::<f32>(TARGET_SCREEN_Y, clamped_target) };
        }
        let mirrored = value_for_target(clamped_target, max_top);
        ui::slider_set_value(slider, mirrored);
        if config::verbose() {
            log::info!("hf_ship_select: camera target {clamped_target:.2} -> slider {mirrored:.2}");
        }
        state.last_value = mirrored;
        state.last_target = clamped_target;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hook_site_and_stolen_bytes_match_the_v163_build() {
        assert_eq!(SITE, 0x1_402b_1d2e);
        assert_eq!(STOLEN, [0xe8, 0x8d, 0x22, 0xf6, 0xff]);
        assert_eq!(CONTINUATION, 0x1_402b_1d33);
        // rel32 from the next instruction lands on the original overlay call.
        let rel = i32::from_le_bytes([STOLEN[1], STOLEN[2], STOLEN[3], STOLEN[4]]);
        assert_eq!(
            (CONTINUATION as isize + rel as isize) as usize,
            OVERLAY_CALL
        );
    }

    #[test]
    fn rows_map_to_scroll_range() {
        assert_eq!(max_top_for_rows(0), 0.0);
        assert_eq!(max_top_for_rows(3), 0.0);
        assert_eq!(max_top_for_rows(4), 1.0);
        assert_eq!(max_top_for_rows(7), 4.0);
        assert!((target_for_value(2.0) - 2.0 * ROW_STEP_WORLD).abs() < 1e-5);
        assert_eq!(value_for_target(1_000.0, 4.0), 4.0);
        assert_eq!(value_for_target(-50.0, 4.0), 0.0);
    }
}
