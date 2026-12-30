//! Native GUI / Slider construction and inspection for Steam 1.163.
//!
//! The scroll bar is a real native `Slider` element with the same assets and defaults as the
//! editor's ship-loading list (`List_BuildScrollList`): `slider_std` track, `slider_green` fill,
//! native `Slider_DragValueToCursor` drag handling. Fields are written directly instead of calling
//! the stack-heavy `Body_ConfigureGuiShell` initializer from a Patchy callback.

use std::ffi::c_char;
use std::sync::Mutex;

use crate::mem;

const NEW_ALLOC: usize = 0x1_4033_4094;
/// `GUI_DefaultConstructor` (`0x14012a910`): Node/Body/GUI construction and default strings.
const GUI_DEFAULT_CONSTRUCTOR: usize = 0x1_4012_a910;
/// `Body_AddSprite` (`0x14001be50`): resolves a GUI sprite/animation by resource name.
const BODY_ADD_SPRITE: usize = 0x1_4001_be50;
/// `resetGuiStrings` (`0x14015cc30`): clears the default `gui_std*` button art and media handle.
const GUI_RESET_STRINGS: usize = 0x1_4015_cc30;
/// `Gui_LayoutText` (`0x1401636d0`): lays out rich-label markup (font/align/color directives).
const GUI_LAYOUT_TEXT: usize = 0x1_4016_36d0;
/// `Slider_Constructor` (`0x14012b4a0`): `GUI_DefaultConstructor` + Slider vtable + defaults.
const SLIDER_CONSTRUCTOR: usize = 0x1_4012_b4a0;
const MESH_CONSTRUCTOR: usize = 0x1_4027_e9e0;
const HANDLE_BODY_MESH: usize = 0x1_4001_c300;
const GUI_SET_POSITION: usize = 0x1_4005_20b0;
/// `Gui_LoadAndInitElements` (`0x1401636b0`): inserts the element into `GUI_ELEMENTS` by name.
const GUI_REGISTER: usize = 0x1_4016_36b0;
const STRING_ASSIGN: usize = 0x1_4001_5390;
const BODY_UPDATE_HUD_MARKERS: usize = 0x1_4002_d7b0;
const GUI_FIND_ELEMENT: usize = 0x1_401a_9170;
/// `Slider_SetValue` (`0x14016bf00`, Slider vtable `+0x2f0`).
const SLIDER_SET_VALUE: usize = 0x1_4016_bf00;

const NODE_ADD_SLOT: usize = 0x50;
const GUI_LOAD_SLOT: usize = 0x88;

// Body / Gui field offsets (`highfleet-rs` v1_163 plus observed fields).
const NODE_STATE: usize = 0x48;
const BODY_MESH: usize = 0x1b8;
const BODY_META: usize = 0x1c0;
const BODY_DENSITY: usize = 0x1d0;
const BODY_LAYER: usize = 0x1f0;
const BODY_HITBOX_WIDTH: usize = 0x218;
const BODY_HITBOX_HEIGHT: usize = 0x21c;
const BODY_STAGE: usize = 0x8d8;
const BODY_OPACITY: usize = 0x8f8;
const BODY_GUI: usize = 0x91c;
const BODY_SCALABLE: usize = 0x91d;
const BODY_SHAKE_ENABLED: usize = 0x91e;
const BODY_SCALE_X: usize = 0x920;
const BODY_SCALE_Y: usize = 0x924;
const BODY_RENDERLINES: usize = 0x929;
const BODY_SHADOW: usize = 0x944;
const BODY_COMPUTED_OPACITY: usize = 0x98c;
const BODY_AMBIENT: usize = 0xa14;
const BODY_HELP_INDEX: usize = 0xa34;
const BODY_FOCUSABLE: usize = 0xa38;
const BODY_DRAGABLE: usize = 0xa39;
const BODY_SLIDEABLE: usize = 0xa3a;
const BODY_SELECTABLE: usize = 0xa3c;
const GUI_IDENTIFIER: usize = 0xa40;
/// `Node.children` header pointer (`DLL<Node>` sentinel: next `+0`, prev `+8`, data `+0x10`).
const NODE_CHILDREN: usize = 0x100;
const BODY_SPRITES: usize = 0x8c0;
const SPRITE_SCALE_X: usize = 0x68;
const SPRITE_SCALE_Y: usize = 0x6c;
const GUI_VALUE: usize = 0xa80;
const GUI_MIN: usize = 0xa84;
const GUI_MAX: usize = 0xa88;
const GUI_BACKNAME: usize = 0xab8;
const GUI_BACKNAME_FOCUS: usize = 0xad8;
const GUI_BACKNAME_USE: usize = 0xaf8;
const GUI_REGISTRY_CELL: usize = 0xba8;
const GUI_CLICKABLE: usize = 0xca0;
const GUI_CHECKABLE: usize = 0xca1;
const GUI_TEXTABLE: usize = 0xca2;
const GUI_FONT: usize = 0xd88;
const GUI_FONT_SCALE: usize = 0xda8;
const GUI_FONT_BLEND: usize = 0xdac;
const GUI_ALIGN: usize = 0xdb4;
const GUI_TEXT_SHIFT_X: usize = 0xdbc;
const GUI_TEXT_SHIFT_Y: usize = 0xdc0;
const GUI_TEXT_WIDTH: usize = 0xd70;
const GUI_TEXT_HEIGHT: usize = 0xd74;
const GUI_LABEL_COLOUR: usize = 0xd84;
const BODY_INTERACTIVE_OPACITY: usize = 0xca4;
/// `Gui.gui_l1.target`: the card's linked ship node (`Preselect_BuildShipCardScreen`).
const GUI_LINK1_TARGET: usize = 0xbc0;

// Slider extras (`highfleet-rs` `v1_163::Slider`).
const SLIDER_RENDER_VALUE: usize = 0xe70;
const SLIDER_IS_FLOAT: usize = 0xe71;
const SLIDER_OVERMAX: usize = 0xe74;
const SLIDER_BACKNAME_BAR: usize = 0xe78;
const SLIDER_BAR_MEDIA: usize = 0xe98;

/// The current level root ("world" node all preselect GUI elements are children of).
const GLOBAL_NODE: usize = 0x1_47fc_6f88;
/// `GUI_ELEMENTS` sentinel pointer and count.
const GUI_ELEMENTS: usize = 0x1_43a_13ac8;
const GUI_ELEMENTS_COUNT: usize = 0x1_43a_13ad0;

const SLIDER_SIZE: usize = 0xea8;
const GUI_SIZE: usize = 0xe70;
const GUI_MESH_SIZE: usize = 0x58;
const NAME_SIZE: usize = 0x20;
const MESH_SIDES: i32 = 4;
const MESH_VERTEX: f32 = 0.707_106_77;
const SHOWN: i32 = 2;
/// `Body_ConfigureGuiShell`'s meta plus bits 0 and 2, which makes `Body_UpdateHudMarkers`
/// append the element to the map-object list the map scene renders from.
const GUI_META: u64 = 0x8_0000_0000_0005;
const SLIDER_VTABLE: usize = 0x1_4036_15c8;

const SCAN_SLACK: usize = 24;
const SCAN_MIN: usize = 256;
const SCAN_MAX: usize = 4096;

type NewFn = unsafe extern "C" fn(usize) -> *mut u8;
type SliderCtorFn = unsafe extern "C" fn(*mut u8) -> *mut u8;
type MeshCtorFn = unsafe extern "C" fn(*mut u8) -> *mut u8;
type HandleMeshFn = unsafe extern "C" fn(*mut u8, i32, f32, f32);
type SetPositionFn = unsafe extern "C" fn(*mut u8, *const f32);
type AssignFn = unsafe extern "C" fn(*mut u8, *const u8) -> *mut u8;
type CallFn = unsafe extern "C" fn(*mut u8);
type MarkersFn = unsafe extern "C" fn(*mut u8, u8);
type FindFn = unsafe extern "C" fn(*const c_char) -> usize;
type AddFn = unsafe extern "C" fn(*mut u8, *mut u8, usize, usize);
type SliderSetValueFn = unsafe extern "C" fn(*mut u8, f32);
type GuiCtorFn = unsafe extern "C" fn(*mut u8, usize) -> *mut u8;
type AddSpriteFn = unsafe extern "C" fn(*mut u8, i32, *const u8, f32, u8, i32) -> *mut u8;
type LayoutTextFn = unsafe extern "C" fn(*mut u8, *mut u8);

/// An `EscadraName` (32 bytes, 8-aligned) that `Gui_LayoutText` may free or reallocate.
#[repr(C, align(8))]
struct NameBuffer([u8; NAME_SIZE]);

static MARKUP: Mutex<NameBuffer> = Mutex::new(NameBuffer([0; NAME_SIZE]));

/// The current world root pointer, or zero.
pub(crate) fn world_root() -> usize {
    mem::pointer(GLOBAL_NODE)
}

/// `FindGuiElement`: first active element with this NUL-terminated identifier.
pub(crate) fn find(name: &[u8]) -> usize {
    let find: FindFn = unsafe { std::mem::transmute(GUI_FIND_ELEMENT) };
    // SAFETY: `name` is a NUL-terminated byte string.
    unsafe { find(name.as_ptr() as *const c_char) }
}

/// Identifier comparison against a NUL-terminated constant without touching native strings.
pub(crate) fn name_is(gui: usize, name: &[u8]) -> bool {
    let address = gui + GUI_IDENTIFIER;
    if gui == 0 || !mem::readable(address, 0x20) {
        return false;
    }

    let expected = name.len().saturating_sub(1);
    let length = mem::u64_or(address + 0x10, usize::MAX as u64) as usize;
    if length != expected {
        return false;
    }

    let capacity = mem::u64_or(address + 0x18, 0) as usize;
    let buffer = if capacity < 16 {
        address
    } else {
        mem::pointer(address)
    };
    if buffer == 0 || !mem::readable(buffer, length) {
        return false;
    }

    // SAFETY: just proved readable for `length` bytes.
    let bytes = unsafe { std::slice::from_raw_parts(buffer as *const u8, length) };
    bytes == &name[..expected]
}

/// Whether the element's identifier starts with `prefix` (without a trailing NUL).
pub(crate) fn name_starts_with(gui: usize, prefix: &[u8]) -> bool {
    let address = gui + GUI_IDENTIFIER;
    if gui == 0 || !mem::readable(address, 0x20) {
        return false;
    }

    let length = mem::u64_or(address + 0x10, usize::MAX as u64) as usize;
    if length < prefix.len() {
        return false;
    }

    let capacity = mem::u64_or(address + 0x18, 0) as usize;
    let buffer = if capacity < 16 {
        address
    } else {
        mem::pointer(address)
    };
    if buffer == 0 || !mem::readable(buffer, prefix.len()) {
        return false;
    }

    // SAFETY: just proved readable for `prefix.len()` bytes.
    let bytes = unsafe { std::slice::from_raw_parts(buffer as *const u8, prefix.len()) };
    bytes == prefix
}

/// Direct children of a node (`+0x100` sentinel list), bounded.
pub(crate) fn children(node: usize) -> Vec<usize> {
    let mut result = Vec::new();
    if node == 0 || !mem::readable(node + NODE_CHILDREN, 8) {
        return result;
    }

    let sentinel = mem::pointer(node + NODE_CHILDREN);
    if sentinel == 0 || !mem::readable(sentinel, 0x18) {
        return result;
    }

    let mut entry = mem::pointer(sentinel);
    for _ in 0..256 {
        if entry == sentinel || entry == 0 || !mem::readable(entry, 0x18) {
            break;
        }
        let child = mem::pointer(entry + 0x10);
        if child != 0 {
            result.push(child);
        }
        entry = mem::pointer(entry);
    }
    result
}

/// `node` followed by all descendants, depth-first.
pub(crate) fn subtree(node: usize) -> Vec<usize> {
    let mut result = Vec::new();
    let mut stack = vec![node];
    while let Some(current) = stack.pop() {
        if current == 0 || result.contains(&current) || result.len() >= 512 {
            continue;
        }
        result.push(current);
        stack.extend(children(current));
    }
    result
}

/// Last child of a node, or zero when it has none.
pub(crate) fn last_child(node: usize) -> usize {
    if node == 0 || !mem::readable(node + NODE_CHILDREN, 8) {
        return 0;
    }

    let sentinel = mem::pointer(node + NODE_CHILDREN);
    if sentinel == 0 || !mem::readable(sentinel, 0x18) {
        return 0;
    }

    let previous = mem::pointer(sentinel + 8);
    if previous == 0 || previous == sentinel || !mem::readable(previous, 0x18) {
        return 0;
    }
    mem::pointer(previous + 0x10)
}

/// The ship node linked by a `PRESELECT_CARD` (`Gui.gui_l1.target`).
pub(crate) fn card_node(card: usize) -> usize {
    mem::pointer(card + GUI_LINK1_TARGET)
}

/// Visits every registered element (active and hidden); `None` when the list walk is incomplete.
pub(crate) fn all_elements() -> Option<Vec<usize>> {
    let head = mem::pointer(GUI_ELEMENTS);
    if head == 0 || !mem::readable(head, 0x18) {
        return None;
    }
    let count = mem::u64_or(GUI_ELEMENTS_COUNT, 0) as usize;
    let limit = count.saturating_add(SCAN_SLACK).clamp(SCAN_MIN, SCAN_MAX);

    let mut elements = Vec::new();
    let mut node = mem::pointer(head);
    for _ in 0..limit {
        if node == head {
            return Some(elements);
        }
        if !mem::readable(node, 0x18) {
            return None;
        }
        let gui = mem::pointer(node + 0x10);
        if gui == 0 || !mem::readable(gui, 8) {
            return None;
        }
        elements.push(gui);
        node = mem::pointer(node);
    }
    None
}

pub(crate) fn state(gui: usize) -> Option<i32> {
    (gui != 0 && mem::readable(gui + NODE_STATE, 4)).then(|| mem::i32_or(gui + NODE_STATE, 0))
}

pub(crate) fn hide(gui: usize) {
    if gui != 0 && state(gui) != Some(0) && mem::readable(gui + NODE_STATE, 4) {
        // SAFETY: state field was just proved readable/writable.
        unsafe { mem::write::<i32>(gui + NODE_STATE, 0) };
    }
}

/// Writes the raw node state (`0` hidden, `2` shown).
pub(crate) fn set_state(gui: usize, state: i32) {
    if gui != 0 && mem::readable(gui + NODE_STATE, 4) {
        // SAFETY: state field was just proved readable/writable.
        unsafe { mem::write::<i32>(gui + NODE_STATE, state) };
    }
}

/// Whether `gui` is a live Slider element carrying our identifier.
pub(crate) fn slider_ok(gui: usize, name: &[u8]) -> bool {
    if gui == 0 || !mem::readable(gui, SLIDER_SIZE) {
        return false;
    }
    let vtable = mem::pointer(gui);
    if vtable != SLIDER_VTABLE {
        return false;
    }
    if !name_is(gui, name) {
        return false;
    }
    state(gui) == Some(SHOWN)
}

pub(crate) fn slider_value(gui: usize) -> f32 {
    mem::f32_or(gui + GUI_VALUE, 0.0)
}

/// Calls the native `Slider_SetValue` (clamps nothing itself; callers clamp).
pub(crate) fn slider_set_value(gui: usize, value: f32) {
    let set: SliderSetValueFn = unsafe { std::mem::transmute(SLIDER_SET_VALUE) };
    // SAFETY: `gui` is a live Slider element on the game thread.
    unsafe { set(gui as *mut u8, value) };
}

/// Updates min/max (and the slider's `m_overmax`) to `0..max`.
pub(crate) fn slider_set_range(gui: usize, max: f32) {
    if gui == 0 || !mem::readable(gui + SLIDER_BAR_MEDIA, 8) {
        return;
    }
    let max = max.max(0.0);
    // SAFETY: `gui` is a live Slider element on the game thread.
    unsafe {
        mem::write::<f32>(gui + GUI_MIN, 0.0);
        mem::write::<f32>(gui + GUI_MAX, max);
        mem::write::<f32>(gui + SLIDER_OVERMAX, max);
    }
}

unsafe fn assign(destination: usize, text: &[u8]) {
    let assign: AssignFn = unsafe { std::mem::transmute(STRING_ASSIGN) };
    // SAFETY: destination is a live EscadraName on the game thread; text is NUL-terminated.
    unsafe { assign(destination as *mut u8, text.as_ptr()) };
}

unsafe fn build_mesh(gui: usize, width: f32, height: f32) {
    let new: NewFn = unsafe { std::mem::transmute(NEW_ALLOC) };
    let constructor: MeshCtorFn = unsafe { std::mem::transmute(MESH_CONSTRUCTOR) };
    let raw = unsafe { new(GUI_MESH_SIZE) };
    if raw.is_null() {
        return;
    }
    // SAFETY: `raw` is a fresh allocation of the mesh size.
    let mesh = unsafe { constructor(raw) };
    if mesh.is_null() {
        return;
    }
    // SAFETY: `gui` is a fresh Gui; the mesh field is writable.
    unsafe { mem::write::<usize>(gui + BODY_MESH, mesh as usize) };

    let handle: HandleMeshFn = unsafe { std::mem::transmute(HANDLE_BODY_MESH) };
    // SAFETY: `gui` is a fresh Body; the call builds the 4-gon shell mesh.
    unsafe {
        handle(
            gui as *mut u8,
            MESH_SIDES,
            width * MESH_VERTEX,
            height * MESH_VERTEX,
        )
    };
}

/// Moves a screen-space GUI element through `setXposYpos` (`0x1400520b0`).
pub(crate) fn place_card(gui: usize, x: f32, y: f32) {
    if gui == 0 || !mem::readable(gui, 8) {
        return;
    }
    let set: SetPositionFn = unsafe { std::mem::transmute(GUI_SET_POSITION) };
    let position = [x, y];
    // SAFETY: `gui` is a live Gui on the game thread; the vector pointer is local.
    unsafe { set(gui as *mut u8, position.as_ptr()) };
}

/// `safeSetBodyPosition(Body*, float x, float y)` (`0x1400521f0`): moves a world-space body.
pub(crate) fn set_body_position(gui: usize, x: f32, y: f32) {
    if gui == 0 || !mem::readable(gui, 8) {
        return;
    }
    let set: unsafe extern "C" fn(usize, f32, f32) =
        unsafe { std::mem::transmute(0x1_4005_21f0usize) };
    // SAFETY: `gui` is a live Body on the game thread.
    unsafe { set(gui, x, y) };
}

/// Lays out rich-label markup (`{font=...}{align=...}{color=...}text@line...`) on a live GUI.
///
/// # Safety
///
/// `gui` must be a live Gui on the game thread.
unsafe fn layout_markup(gui: usize, markup: &[u8]) {
    let mut buffer = MARKUP
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let name = buffer.0.as_mut_ptr() as usize;
    let owned = (markup.last() != Some(&0)).then(|| {
        let mut terminated = Vec::with_capacity(markup.len() + 1);
        terminated.extend_from_slice(markup);
        terminated.push(0);
        terminated
    });
    let bytes = owned.as_deref().unwrap_or(markup);
    // SAFETY: the temporary is the engine's EscadraName layout input and is NUL-terminated.
    unsafe { assign(name, bytes) };
    let layout: LayoutTextFn = unsafe { std::mem::transmute(GUI_LAYOUT_TEXT) };
    // SAFETY: `name` points at a live EscadraName; the layout owns and tidies it.
    unsafe { layout(gui as *mut u8, name as *mut u8) };
}

/// Relays a rich-label markup on a live button and re-centres its text vertically.
///
/// # Safety
///
/// Must be called on the game thread for a live `Gui` element.
pub(crate) unsafe fn set_label(gui: usize, markup: &[u8], height: f32) {
    if gui == 0 || !mem::readable(gui + GUI_TEXT_HEIGHT, 4) {
        return;
    }
    // SAFETY: `gui` is a live element on the game thread.
    unsafe { layout_markup(gui, markup) };
    let text_height = mem::i32_or(gui + GUI_TEXT_HEIGHT, 0) as f32;
    // SAFETY: the text shift field was just proved readable/writable.
    unsafe { mem::write::<f32>(gui + GUI_TEXT_SHIFT_Y, (height - text_height) * 0.5) };
}

/// Builds a screen-space button element with the native `gui_std` button art and a rich label.
///
/// `vtable` is the element's vtable (a copy of the Gui vtable with the click slot replaced).
///
/// # Safety
///
/// Must be called on the game thread while the preselect level root is alive.
pub(crate) unsafe fn build_button(
    name: &[u8],
    markup: &[u8],
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    vtable: usize,
) -> Option<usize> {
    let root = world_root();
    if root == 0 || !mem::readable(root, 0x18) {
        log::error!("hf_ship_select: world root is null; cannot build button");
        return None;
    }
    if vtable == 0 || !mem::readable(vtable, 8) {
        log::error!("hf_ship_select: Gui vtable copy unavailable; cannot build button");
        return None;
    }

    let new: NewFn = unsafe { std::mem::transmute(NEW_ALLOC) };
    let constructor: GuiCtorFn = unsafe { std::mem::transmute(GUI_DEFAULT_CONSTRUCTOR) };
    let raw = unsafe { new(GUI_SIZE) };
    if raw.is_null() {
        log::error!("hf_ship_select: allocation of a button failed");
        return None;
    }
    // SAFETY: `raw` is a fresh Gui-sized allocation.
    let gui = unsafe { constructor(raw, 0) } as usize;
    if gui == 0 || !mem::readable(gui, GUI_SIZE) {
        log::error!("hf_ship_select: Gui constructor returned a bad pointer");
        return None;
    }

    unsafe {
        // The custom vtable only differs in the click slot; every other entry is the engine's.
        mem::write::<usize>(gui, vtable);
        assign(gui + GUI_IDENTIFIER, name);
        write_shell_flags(gui);
        build_mesh(gui, width, height);
    }

    let set_position: SetPositionFn = unsafe { std::mem::transmute(GUI_SET_POSITION) };
    let requested = [x, y];
    unsafe { set_position(gui as *mut u8, requested.as_ptr()) };

    // Register by identifier, then restore the exact hit-box size.
    let register: CallFn = unsafe { std::mem::transmute(GUI_REGISTER) };
    unsafe {
        mem::write::<usize>(gui + GUI_REGISTRY_CELL, 0);
        register(gui as *mut u8);
        mem::write::<f32>(gui + BODY_HITBOX_WIDTH, width);
        mem::write::<f32>(gui + BODY_HITBOX_HEIGHT, height);
    }

    // Attach under the current level root, then set the final position again.
    let root_vtable = mem::pointer(root);
    if root_vtable == 0 {
        log::error!("hf_ship_select: world root has no vtable; hiding button");
        unsafe { mem::write::<i32>(gui + NODE_STATE, 0) };
        return None;
    }
    let add: AddFn = unsafe { std::mem::transmute(mem::pointer(root_vtable + NODE_ADD_SLOT)) };
    unsafe {
        add(root as *mut u8, gui as *mut u8, 0, 0);
        set_position(gui as *mut u8, requested.as_ptr());
    }

    unsafe {
        // Stage 0x3c: same layer as the vanilla cards, below the hover overview and HUD panels.
        mem::write::<i32>(gui + BODY_STAGE, 0x3c);
        mem::write::<i32>(gui + BODY_LAYER, 0);
        mem::write::<i32>(gui + NODE_STATE, SHOWN);
        mem::write::<u8>(gui + GUI_CLICKABLE, 1);
        mem::write::<u8>(gui + GUI_CHECKABLE, 0);
        mem::write::<u8>(gui + GUI_TEXTABLE, 0);
        mem::write::<f32>(gui + GUI_FONT_SCALE, 1.0);
        mem::write::<i32>(gui + GUI_ALIGN, 0);
        mem::write::<f32>(gui + GUI_TEXT_SHIFT_X, 0.0);
        mem::write::<f32>(gui + GUI_TEXT_SHIFT_Y, 0.0);
    }

    // Keep the native gray button art: drop the constructor defaults, then name the three
    // `gui_std` distortion states and let GUI::Load resolve them.
    let reset_strings: CallFn = unsafe { std::mem::transmute(GUI_RESET_STRINGS) };
    unsafe {
        reset_strings(gui as *mut u8);
        assign(gui + GUI_BACKNAME, b"gui_std\0");
        assign(gui + GUI_BACKNAME_FOCUS, b"gui_std_focus\0");
        assign(gui + GUI_BACKNAME_USE, b"gui_std_click\0");
    }

    let markers: MarkersFn = unsafe { std::mem::transmute(BODY_UPDATE_HUD_MARKERS) };
    unsafe { markers(gui as *mut u8, 1) };

    let vtable = mem::pointer(gui);
    let load: CallFn = unsafe { std::mem::transmute(mem::pointer(vtable + GUI_LOAD_SLOT)) };
    unsafe { load(gui as *mut u8) };
    unsafe { layout_markup(gui, markup) };

    let text_height = mem::i32_or(gui + GUI_TEXT_HEIGHT, 0) as f32;
    let text_width = mem::i32_or(gui + GUI_TEXT_WIDTH, 0);
    unsafe {
        mem::write::<f32>(gui + GUI_TEXT_SHIFT_Y, (height - text_height) * 0.5);
    }

    if find(name) != gui {
        log::error!("hf_ship_select: button was built but not registered; hiding it");
        unsafe { mem::write::<i32>(gui + NODE_STATE, 0) };
        return None;
    }

    log::info!(
        "hf_ship_select: button '{}' built gui={gui:#x} pos=({x:.1},{y:.1}) size={width:.0}x{height:.0} text={text_width}x{text_height:.0}",
        String::from_utf8_lossy(&name[..name.len().saturating_sub(1)]),
    );
    Some(gui)
}

/// Builds a screen-space card element (fixed-size box with a card-frame sprite and rich text).
///
/// `vtable` is the element's vtable (a copy of the Gui vtable with the click slot replaced);
/// `frame` is a NUL-terminated sprite resource name (for example `shipcard_green`).
///
/// # Safety
///
/// Must be called on the game thread while the preselect level root is alive.
pub(crate) unsafe fn build_card(
    name: &[u8],
    frame: &[u8],
    markup: &[u8],
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    vtable: usize,
) -> Option<usize> {
    let root = world_root();
    if root == 0 || !mem::readable(root, 0x18) {
        log::error!("hf_ship_select: world root is null; cannot build card");
        return None;
    }
    if vtable == 0 || !mem::readable(vtable, 8) {
        log::error!("hf_ship_select: Gui vtable copy unavailable; cannot build card");
        return None;
    }

    let new: NewFn = unsafe { std::mem::transmute(NEW_ALLOC) };
    let constructor: GuiCtorFn = unsafe { std::mem::transmute(GUI_DEFAULT_CONSTRUCTOR) };
    let raw = unsafe { new(GUI_SIZE) };
    if raw.is_null() {
        log::error!("hf_ship_select: allocation of a folder card failed");
        return None;
    }
    // SAFETY: `raw` is a fresh Gui-sized allocation.
    let gui = unsafe { constructor(raw, 0) } as usize;
    if gui == 0 || !mem::readable(gui, GUI_SIZE) {
        log::error!("hf_ship_select: Gui constructor returned a bad pointer");
        return None;
    }

    unsafe {
        // The custom vtable only differs in the click slot; every other entry is the engine's.
        mem::write::<usize>(gui, vtable);
        assign(gui + GUI_IDENTIFIER, name);
        write_shell_flags(gui);
        build_mesh(gui, width, height);
    }

    let set_position: SetPositionFn = unsafe { std::mem::transmute(GUI_SET_POSITION) };
    let requested = [x, y];
    unsafe { set_position(gui as *mut u8, requested.as_ptr()) };

    // Register by identifier, then restore the exact hit-box size.
    let register: CallFn = unsafe { std::mem::transmute(GUI_REGISTER) };
    unsafe {
        mem::write::<usize>(gui + GUI_REGISTRY_CELL, 0);
        register(gui as *mut u8);
        mem::write::<f32>(gui + BODY_HITBOX_WIDTH, width);
        mem::write::<f32>(gui + BODY_HITBOX_HEIGHT, height);
    }

    // Attach under the current level root, then set the final position again.
    let root_vtable = mem::pointer(root);
    if root_vtable == 0 {
        log::error!("hf_ship_select: world root has no vtable; hiding card");
        unsafe { mem::write::<i32>(gui + NODE_STATE, 0) };
        return None;
    }
    let add: AddFn = unsafe { std::mem::transmute(mem::pointer(root_vtable + NODE_ADD_SLOT)) };
    unsafe {
        add(root as *mut u8, gui as *mut u8, 0, 0);
        set_position(gui as *mut u8, requested.as_ptr());
    }

    unsafe {
        // Stage 0x3c: level with the vanilla cards, below the hover overview (0x3d) and HUD.
        mem::write::<i32>(gui + BODY_STAGE, 0x3c);
        mem::write::<i32>(gui + BODY_LAYER, 0);
        mem::write::<i32>(gui + NODE_STATE, SHOWN);
        mem::write::<u8>(gui + GUI_CLICKABLE, 1);
        mem::write::<u8>(gui + GUI_CHECKABLE, 0);
        mem::write::<u8>(gui + GUI_TEXTABLE, 0);
        mem::write::<f32>(gui + GUI_FONT_SCALE, 1.0);
        mem::write::<i32>(gui + GUI_ALIGN, 0);
        mem::write::<f32>(gui + GUI_TEXT_SHIFT_X, 0.0);
        mem::write::<f32>(gui + GUI_TEXT_SHIFT_Y, 0.0);
    }

    // Card frame sprite (the same art vanilla ship cards use).
    let add_sprite: AddSpriteFn = unsafe { std::mem::transmute(BODY_ADD_SPRITE) };
    unsafe {
        add_sprite(gui as *mut u8, 0, frame.as_ptr(), -1.0, 0, -1);
        let sprites_begin = mem::pointer(gui + BODY_SPRITES);
        if sprites_begin != 0 {
            let sprite = mem::pointer(sprites_begin);
            if sprite != 0 && mem::readable(sprite + SPRITE_SCALE_Y, 4) {
                mem::write::<f32>(sprite + SPRITE_SCALE_X, 1.0);
                mem::write::<f32>(sprite + SPRITE_SCALE_Y, 1.0);
            }
        }
    }

    // Drop the constructor's default `gui_std*` button distortion so only the card frame sprite
    // and the rich label remain (the vanilla ship cards do the same after their `Load`).
    let reset_strings: CallFn = unsafe { std::mem::transmute(GUI_RESET_STRINGS) };
    unsafe { reset_strings(gui as *mut u8) };

    let markers: MarkersFn = unsafe { std::mem::transmute(BODY_UPDATE_HUD_MARKERS) };
    unsafe { markers(gui as *mut u8, 1) };

    let vtable = mem::pointer(gui);
    let load: CallFn = unsafe { std::mem::transmute(mem::pointer(vtable + GUI_LOAD_SLOT)) };
    unsafe { load(gui as *mut u8) };
    unsafe { layout_markup(gui, markup) };

    // Centre the rich-label block vertically inside the card box (Gui_Draw draws the label from
    // `screenPos.y - size.y * 0.5 + textShiftY`).
    let text_height = mem::i32_or(gui + GUI_TEXT_HEIGHT, 0) as f32;
    let text_width = mem::i32_or(gui + GUI_TEXT_WIDTH, 0);
    unsafe {
        mem::write::<f32>(gui + GUI_TEXT_SHIFT_Y, (height - text_height) * 0.5);
    }

    if find(name) != gui {
        log::error!("hf_ship_select: folder card was built but not registered; hiding it");
        unsafe { mem::write::<i32>(gui + NODE_STATE, 0) };
        return None;
    }

    log::info!(
        "hf_ship_select: card '{}' built gui={gui:#x} pos=({x:.1},{y:.1}) size={width:.0}x{height:.0} text={text_width}x{text_height:.0}",
        String::from_utf8_lossy(&name[..name.len().saturating_sub(1)]),
    );
    Some(gui)
}

/// Shared shell flags for a fresh `Gui` built directly (same as `Body_ConfigureGuiShell`).
unsafe fn write_shell_flags(gui: usize) {
    unsafe {
        mem::write::<u64>(gui + BODY_META, GUI_META);
        mem::write::<u8>(gui + BODY_GUI, 1);
        mem::write::<u8>(gui + BODY_SCALABLE, 0);
        mem::write::<u8>(gui + BODY_SHAKE_ENABLED, 0);
        mem::write::<u8>(gui + BODY_RENDERLINES, 0);
        mem::write::<f32>(gui + BODY_SHADOW, 0.0);
        mem::write::<f32>(gui + BODY_AMBIENT, 1.0);
        mem::write::<f32>(gui + BODY_OPACITY, 1.0);
        mem::write::<f32>(gui + BODY_COMPUTED_OPACITY, 1.0);
        mem::write::<i32>(gui + BODY_HELP_INDEX, 1);
        // `Body_UpdateHudMarkers` adds only focusable bodies to the per-layer focus list that
        // `Scene_PickNodeAtScreenPoint` scans; without this flag the card cannot be hovered/clicked.
        mem::write::<u8>(gui + BODY_FOCUSABLE, 1);
        mem::write::<u8>(gui + BODY_DRAGABLE, 0);
        mem::write::<u8>(gui + BODY_SLIDEABLE, 0);
        mem::write::<u8>(gui + BODY_SELECTABLE, 0);
        mem::write::<f32>(gui + BODY_SCALE_X, 1.0);
        mem::write::<f32>(gui + BODY_SCALE_Y, 1.0);
        mem::write::<f32>(gui + BODY_DENSITY, 0.0);
        mem::write::<f32>(gui + BODY_INTERACTIVE_OPACITY, 0.0);
        mem::write::<u32>(gui + GUI_FONT_BLEND, 2);
        mem::write::<u32>(gui + GUI_LABEL_COLOUR, 0);
        assign(gui + GUI_FONT, b"dinpro_18_med\0");
    }
}

/// Builds and attaches one native vertical Slider with the editor list's scroll bar look.
///
/// * `name` - NUL-terminated unique identifier for the element.
/// * `x`, `y` - screen-space centre in the virtual 1920x1080 frame (centre origin, y down).
/// * `width`, `height` - hit box and drawn extent.
/// * `max` - slider maximum (`min` is 0).
/// * `value` - initial slider value.
///
/// # Safety
///
/// Must be called on the game thread while the preselect level root is alive.
pub(crate) unsafe fn build_slider(
    name: &[u8],
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    max: f32,
    value: f32,
) -> Option<usize> {
    let root = world_root();
    if root == 0 || !mem::readable(root, 0x18) {
        log::error!("hf_ship_select: world root is null; cannot build the scrollbar");
        return None;
    }

    let new: NewFn = unsafe { std::mem::transmute(NEW_ALLOC) };
    let constructor: SliderCtorFn = unsafe { std::mem::transmute(SLIDER_CONSTRUCTOR) };
    let raw = unsafe { new(SLIDER_SIZE) };
    if raw.is_null() {
        log::error!("hf_ship_select: allocation of the scrollbar slider failed");
        return None;
    }
    // SAFETY: `raw` is a fresh Slider-sized allocation.
    let gui = unsafe { constructor(raw) } as usize;
    if gui == 0 || !mem::readable(gui, SLIDER_SIZE) {
        log::error!("hf_ship_select: Slider constructor returned a bad pointer");
        return None;
    }

    // Identifier and art: the slider draws `barMedia` (from `m_backname_bar`) as the full track
    // and then `mediaHandle` (from `backname`) as a value-clipped fill. The editor list uses a
    // grey `slider_std` track with a green `slider_green` fill; here the track is `slider_green`
    // and there is no fill, so the bar stays solid green regardless of the scroll position.
    unsafe {
        assign(gui + GUI_IDENTIFIER, name);
        assign(gui + GUI_BACKNAME, b"\0");
        assign(gui + SLIDER_BACKNAME_BAR, b"slider_green\0");
        assign(gui + GUI_FONT, b"flash_large_shadow\0");
    }

    // Shell flags matching Body_ConfigureGuiShell + the map render list bits.
    unsafe {
        mem::write::<u64>(gui + BODY_META, GUI_META);
        mem::write::<u8>(gui + BODY_GUI, 1);
        mem::write::<u8>(gui + BODY_SCALABLE, 0);
        mem::write::<u8>(gui + BODY_SHAKE_ENABLED, 0);
        mem::write::<u8>(gui + BODY_RENDERLINES, 0);
        mem::write::<f32>(gui + BODY_SHADOW, 0.0);
        mem::write::<f32>(gui + BODY_AMBIENT, 1.0);
        mem::write::<f32>(gui + BODY_OPACITY, 1.0);
        mem::write::<f32>(gui + BODY_COMPUTED_OPACITY, 1.0);
        mem::write::<i32>(gui + BODY_HELP_INDEX, 1);
        mem::write::<u8>(gui + BODY_FOCUSABLE, 1);
        mem::write::<u8>(gui + BODY_DRAGABLE, 0);
        mem::write::<u8>(gui + BODY_SLIDEABLE, 1);
        mem::write::<u8>(gui + BODY_SELECTABLE, 0);
        mem::write::<f32>(gui + BODY_SCALE_X, 1.0);
        mem::write::<f32>(gui + BODY_SCALE_Y, 1.0);
        mem::write::<f32>(gui + BODY_DENSITY, 0.0);
        mem::write::<f32>(gui + BODY_INTERACTIVE_OPACITY, 0.0);
        mem::write::<u32>(gui + GUI_FONT_BLEND, 2);
        mem::write::<u32>(gui + GUI_LABEL_COLOUR, 0);

        // Slider state: continuous float value; no numeric label.
        mem::write::<u8>(gui + SLIDER_RENDER_VALUE, 0);
        mem::write::<u8>(gui + SLIDER_IS_FLOAT, 1);
        mem::write::<f32>(gui + GUI_MIN, 0.0);
        mem::write::<f32>(gui + GUI_MAX, max.max(0.0));
        mem::write::<f32>(gui + SLIDER_OVERMAX, max.max(0.0));

        build_mesh(gui, width, height);
    }

    let set_position: SetPositionFn = unsafe { std::mem::transmute(GUI_SET_POSITION) };
    let requested = [x, y];
    unsafe { set_position(gui as *mut u8, requested.as_ptr()) };

    // Register by identifier, then restore the exact hit-box size.
    let register: CallFn = unsafe { std::mem::transmute(GUI_REGISTER) };
    unsafe {
        mem::write::<usize>(gui + GUI_REGISTRY_CELL, 0);
        register(gui as *mut u8);
        mem::write::<f32>(gui + BODY_HITBOX_WIDTH, width);
        mem::write::<f32>(gui + BODY_HITBOX_HEIGHT, height);
    }

    // Attach under the current level root, then set the final centre-origin position again.
    let root_vtable = mem::pointer(root);
    if root_vtable == 0 {
        log::error!("hf_ship_select: world root has no vtable; hiding scrollbar");
        unsafe { mem::write::<i32>(gui + NODE_STATE, 0) };
        return None;
    }
    let add: AddFn = unsafe { std::mem::transmute(mem::pointer(root_vtable + NODE_ADD_SLOT)) };
    unsafe { add(root as *mut u8, gui as *mut u8, 0, 0) };
    unsafe { set_position(gui as *mut u8, requested.as_ptr()) };

    unsafe {
        // Stage 0x3c: above the background pages/caption, below the hover ship overview
        // (`SHIPDESC_MAIN`, stage 0x3d) and the HUD panels (0x41+), so the flyout covers the bar
        // where they overlap instead of the bar drawing over the flyout.
        mem::write::<i32>(gui + BODY_STAGE, 0x3c);
        mem::write::<i32>(gui + BODY_LAYER, 0);
        mem::write::<i32>(gui + NODE_STATE, SHOWN);
        mem::write::<u8>(gui + GUI_CLICKABLE, 1);
        mem::write::<u8>(gui + GUI_CHECKABLE, 0);
        mem::write::<u8>(gui + GUI_TEXTABLE, 0);
        mem::write::<f32>(gui + GUI_FONT_SCALE, 1.0);
        mem::write::<i32>(gui + GUI_ALIGN, 0);
        mem::write::<f32>(gui + GUI_TEXT_SHIFT_X, 0.0);
        mem::write::<f32>(gui + GUI_TEXT_SHIFT_Y, 0.0);
    }

    let markers: MarkersFn = unsafe { std::mem::transmute(BODY_UPDATE_HUD_MARKERS) };
    unsafe { markers(gui as *mut u8, 1) };

    // Load: Slider's +0x88 (LoadGuiSlider) resolves `slider_std` into barMedia and calls GUI_Load
    // to resolve `slider_green` into mediaHandle.
    let vtable = mem::pointer(gui);
    let load: CallFn = unsafe { std::mem::transmute(mem::pointer(vtable + GUI_LOAD_SLOT)) };
    unsafe { load(gui as *mut u8) };

    slider_set_value(gui, value.max(0.0).min(max.max(0.0)));

    if find(name) != gui {
        log::error!("hf_ship_select: scrollbar slider was built but not registered; hiding it");
        unsafe { mem::write::<i32>(gui + NODE_STATE, 0) };
        return None;
    }

    let media = mem::pointer(gui + 0xb78);
    let bar = mem::pointer(gui + SLIDER_BAR_MEDIA);
    if bar == 0 {
        log::warn!(
            "hf_ship_select: scrollbar track art 'slider_green' not resolved (track media=0, fill media={media:#x}); slider will draw blank"
        );
    }

    log::info!(
        "hf_ship_select: scrollbar slider built gui={gui:#x} pos=({x:.1},{y:.1}) size={width:.0}x{height:.0} stage={} master={:#x} root={root:#x}",
        mem::i32_or(gui + BODY_STAGE, -1),
        mem::pointer(gui + 0x88),
    );

    Some(gui)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_v163_addresses_are_the_expected_ones() {
        assert_eq!(SLIDER_CONSTRUCTOR, 0x1_4012_b4a0);
        assert_eq!(GUI_REGISTER, 0x1_4016_36b0);
        assert_eq!(SLIDER_SET_VALUE, 0x1_4016_bf00);
        assert_eq!(GLOBAL_NODE, 0x1_47fc_6f88);
        assert_eq!(GUI_ELEMENTS, 0x1_43a_13ac8);
        assert_eq!(SLIDER_SIZE, 0xea8);
    }

    #[test]
    fn slider_fields_match_the_highfleet_rs_layout() {
        assert_eq!(SLIDER_RENDER_VALUE, 0xe70);
        assert_eq!(SLIDER_IS_FLOAT, 0xe71);
        assert_eq!(SLIDER_OVERMAX, 0xe74);
        assert_eq!(SLIDER_BACKNAME_BAR, 0xe78);
        assert_eq!(SLIDER_BAR_MEDIA, 0xe98);
        assert_eq!(BODY_SLIDEABLE, 0xa3a);
    }
}
