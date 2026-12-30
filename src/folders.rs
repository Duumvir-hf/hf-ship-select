//! Sub-folder cards for the pre-campaign ship selection grid.
//!
//! Ships saved in sub-directories of `Ships/` are loaded into `LIB_SHIPS` through the game's own
//! ship loader (`Ship_LoadSeriaAndMarkPrize`) before the selection screen builds its ship list.
//! On the selection grid, sub-directories appear as folder cards: clicking a folder card shows
//! only that folder's ships (plus its own sub-folders and a `BACK` card) by hiding and
//! re-positioning the vanilla `PRESELECT_CARD` elements; the vanilla screen itself is not rebuilt.

use std::collections::{HashMap, HashSet};
use std::ffi::CString;
use std::path::Path;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard};

use patchy::{ReturnType, Trampoline};

use crate::{mem, sort, ui};

/// `Fleet_RebuildShipListByValue` entry (`0x140216f00`): called just before the preselect screen
/// builds its ship list from `LIB_SHIPS`.
pub(crate) const REBUILD_SITE: usize = 0x1_4021_6f00;
/// `MOV [RSP + 8], RBX` (the function's first instruction, position independent).
pub(crate) const REBUILD_STOLEN: [u8; 5] = [0x48, 0x89, 0x5c, 0x24, 0x08];
pub(crate) const REBUILD_CONTINUATION: usize = 0x1_4021_6f05;

const _: () = assert!(REBUILD_SITE == 0x140216f00);
const _: () = assert!(REBUILD_CONTINUATION == 0x140216f05);

const SUB_RSP_8: [u8; 4] = [0x48, 0x83, 0xec, 0x08];
/// `LEA RSP, [RSP + 8]`: restores RSP without touching flags.
const LEA_RSP_8: [u8; 5] = [0x48, 0x8d, 0x64, 0x24, 0x08];

/// `LIB_SHIPS`: the library root whose children are all loaded ship design nodes.
const LIB_SHIPS: usize = 0x1_43a_13a70;
/// `Ship_LoadSeriaAndMarkPrize(char *seriaPath)`: the vanilla loader used for top-level designs.
const SHIP_LOAD_SERIA: usize = 0x1_401b_08a0;
/// `Creature_CalculateStats(Creature *this, char bSetCreatureValues, char bTestingEditorCraft)`.
/// The vanilla loader does not run it, so the design's battle TWR (`+0x1604`) stays zero and
/// `Fleet_RebuildShipListByValue` skips the ship; run it after loading a sub-folder design.
const CREATURE_CALCULATE_STATS: usize = 0x1_4007_fcf0;
/// Design node: child count and child-list header.
const NODE_CHILDREN_COUNT: usize = 0x108;
const NODE_CHILDREN_HEADER: usize = 0x100;
/// First child node -> its `owner` link target (the design's root `Creature`).
const NODE_OWNER: usize = 0xb8;
/// `Creature.m_ship_name` (`EscadraName`).
const CREATURE_SHIP_NAME: usize = 0xa90;
/// `Creature` battle TWR stat written by `Creature_CalculateStats`.
const CREATURE_BATTLE_TWR: usize = 0x1604;
/// `Creature` telemetry stats used by the extra sort orders.
const CREATURE_PRICE: usize = 0x15d0;
const CREATURE_MASS: usize = 0x15b8;
/// `Creature_GetRoleClassCode(Creature *this)`: 1 attack, 2 interceptor, 3 carrier,
/// 4 strategic, 5 auxiliary (0..5 when unreadable).
const CREATURE_GET_ROLE_CLASS_CODE: usize = 0x1_4007_12d0;

/// `Gui` vtable in the Steam 1.163 image; copied at start-up with the click slot replaced.
const GUI_VTABLE: usize = 0x1_4036_0ed8;
/// Number of bytes copied before the vtable: the MSVC RTTI locator sits at `vtable - 8`
/// (`0x14037e260`) and another class pointer at `vtable - 0x10`; keeping them avoids breaking
/// any RTTI-based class check.
const VTABLE_PREFIX: usize = 0x10;
/// Length up to the next class vtable (`Slider` at `0x1403615c8`).
const GUI_VTABLE_LEN: usize = 0x6f0;
/// `GUI::GUI_HandleClick` slot (`Map_HandleMouseInput` calls `[vtable + 0x108]` on click).
const CLICK_SLOT: usize = 0x108;
/// Vanilla `GUI_HandleClick` entry, expected at `GUI_VTABLE + CLICK_SLOT`.
const VANILLA_CLICK_HANDLER: usize = 0x1_4012_d050;
/// Vanilla `GUI::Load` entry, expected at `GUI_VTABLE + 0x88`.
const VANILLA_LOAD: usize = 0x1_4016_3110;

const TARGET_SCREEN_X: usize = 0x1_4807_5ce8;
/// The map camera vertical target (shared with the scroll bar).
pub(crate) const TARGET_SCREEN_Y: usize = 0x1_4807_5cec;
/// Current camera zoom.
const ZOOM_LEVEL: usize = 0x1_403c_11c4;

const DONE_NAME: &[u8] = b"PRESELECT_DONE\0";
const CARD_NAME: &[u8] = b"PRESELECT_CARD\0";
/// Folder card identifiers start with this prefix (never `PRESELECT`, which the game destroys).
const FOLDER_PREFIX: &[u8] = b"HF_SHIP_FOLDER_";
const BACK_PREFIX: &[u8] = b"HF_SHIP_BACK_";
/// Sort button identifiers start with these prefixes (the generation suffix follows).
const SORT_KEY_PREFIX: &[u8] = b"HF_SHIP_SORT_KEY";
const SORT_DIR_PREFIX: &[u8] = b"HF_SHIP_SORT_DIR";

/// Preselect grid zoom (`ZOOM_LEVEL` in this screen; world units to screen pixels).
const PRESELECT_ZOOM: f32 = 7.000_007;

/// Sort control anchors: in world space, so they scroll with the desk/background/cards instead of
/// staying fixed on the monitor. At scroll row 0 they land in the band between the caption art
/// (bottom at 177 px from the top) and the first card row (top at 223.5 px), left of the grid.
const SORT_WORLD_Y: f32 = -340.0 / PRESELECT_ZOOM;
const SORT_KEY_WORLD_X: f32 = -285.0 / PRESELECT_ZOOM;
const SORT_DIR_WORLD_X: f32 = -137.0 / PRESELECT_ZOOM;
/// Screen-space button size in the virtual 1920x1080 frame.
const SORT_KEY_WIDTH: f32 = 200.0;
const SORT_DIR_WIDTH: f32 = 84.0;
const SORT_BUTTON_HEIGHT: f32 = 36.0;

const SHOWN: i32 = 2;

/// Vanilla card layout (`Preselect_BuildShipCardScreen`): 3 columns, world-space steps.
const GRID_X0: f32 = -18.285_696;
const GRID_Y0: f32 = -28.5714;
const GRID_STEP_X: f32 = 55.714_23;
const GRID_STEP_Y: f32 = 35.714_25;
const COLS: usize = 3;
const CARD_WIDTH: f32 = 380.0;
const CARD_HEIGHT: f32 = 233.0;

/// Card frame sprites (`Static2.res`): folders are green, the back card is red.
const FOLDER_FRAME: &[u8] = b"shipcard_green\0";
const BACK_FRAME: &[u8] = b"shipcard_red\0";

/// A ship design file inside a sub-directory of `Ships/`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct SubfolderFile {
    /// Relative folder path inside `Ships/`, `/`-separated (for example `Frigates/Light`).
    folder: String,
    /// Game-relative path passed to the vanilla loader (`Ships/Frigates/Light/Name.seria`).
    rel_path: String,
}

#[derive(Default)]
struct Loaded {
    /// Lowercased relative paths already handed to `Ship_LoadSeriaAndMarkPrize`.
    attempted: HashSet<String>,
    /// Loaded `LIB_SHIPS` child node -> relative folder inside `Ships/`.
    node_folder: HashMap<usize, String>,
}

static LOADED: LazyLock<Mutex<Loaded>> = LazyLock::new(|| Mutex::new(Loaded::default()));

fn loaded() -> MutexGuard<'static, Loaded> {
    LOADED.lock().unwrap_or_else(|poison| poison.into_inner())
}

/// A folder card element shown in the current view.
struct FolderCard {
    gui: usize,
    folder: String,
    /// Grid slot index while visible in the current view.
    slot: Option<usize>,
    last_x: f32,
    last_y: f32,
}

#[derive(Default)]
struct Screen {
    active: bool,
    done: usize,
    /// Every `PRESELECT_CARD` of this screen instance: `(element, linked ship node)`.
    cards: Vec<(usize, usize)>,
    folder_cards: Vec<FolderCard>,
    back_gui: usize,
    back_slot: Option<usize>,
    back_last_x: f32,
    back_last_y: f32,
    sort_key_gui: usize,
    sort_dir_gui: usize,
    /// Sort order whose labels are currently shown on the sort buttons.
    sort_labels: Option<sort::SortOrder>,
    sort_key_last_x: f32,
    sort_key_last_y: f32,
    sort_dir_last_x: f32,
    sort_dir_last_y: f32,
    /// Relative folder path of the open folder; empty string is the main (root) view.
    current: String,
    layout_dirty: bool,
    tiles: usize,
    /// Element states saved before hiding so showing restores the original states exactly.
    saved_states: HashMap<usize, i32>,
    pending_nav: Option<Nav>,
    reset_requested: bool,
    generation: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Nav {
    Enter(String),
    Up,
}

static SCREEN: LazyLock<Mutex<Screen>> = LazyLock::new(|| Mutex::new(Screen::default()));
static GENERATION: AtomicU32 = AtomicU32::new(0);
static CARD_VTABLE: AtomicUsize = AtomicUsize::new(0);
static PANICKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn screen() -> MutexGuard<'static, Screen> {
    SCREEN.lock().unwrap_or_else(|poison| poison.into_inner())
}

/// Builds the custom Gui vtable (the engine's vtable with the click slot redirected).
pub(crate) fn init() {
    let word = std::mem::size_of::<usize>();
    let prefix_words = VTABLE_PREFIX / word;
    let total_words = prefix_words + GUI_VTABLE_LEN / word;
    let start = GUI_VTABLE - VTABLE_PREFIX;

    let mut table: Vec<usize> = Vec::with_capacity(total_words);
    for index in 0..total_words {
        let address = start + index * word;
        if !mem::readable(address, word) {
            log::error!("hf_ship_select: GUI vtable not readable at {address:#x}");
            return;
        }
        // SAFETY: just proved readable for one pointer.
        table.push(unsafe { mem::read::<usize>(address) });
    }

    if table[prefix_words + CLICK_SLOT / word] != VANILLA_CLICK_HANDLER {
        log::warn!(
            "hf_ship_select: unexpected GUI click slot {:#x} (want {:#x})",
            table[prefix_words + CLICK_SLOT / word],
            VANILLA_CLICK_HANDLER
        );
    }
    if table[prefix_words + 0x88 / word] != VANILLA_LOAD {
        log::warn!(
            "hf_ship_select: unexpected GUI load slot {:#x} (want {:#x})",
            table[prefix_words + 0x88 / word],
            VANILLA_LOAD
        );
    }

    table[prefix_words + CLICK_SLOT / word] = on_card_click as *const () as usize;
    let leaked: &'static mut [usize] = table.leak();
    CARD_VTABLE.store(leaked.as_ptr() as usize + VTABLE_PREFIX, Ordering::Release);
    log::info!(
        "hf_ship_select: card click vtable ready ({} entries, click slot {CLICK_SLOT:#x})",
        leaked.len()
    );
}

/// Trampoline for the `Fleet_RebuildShipListByValue` entry hook: loads sub-folder ships into
/// `LIB_SHIPS` before the vanilla function builds the preselect list.
pub(crate) fn trampoline() -> Trampoline {
    let mut trampoline = Trampoline::new();

    // Entry point: RSP is 8 mod 16, so pad around the preserved call.
    trampoline.bytes(&SUB_RSP_8);
    trampoline.preserved_call(on_before_ship_list as *const (), &[], &[], ReturnType::None);
    trampoline.bytes(&LEA_RSP_8);

    // Replay the stolen prologue, then continue in the original function.
    trampoline.bytes(&REBUILD_STOLEN);
    trampoline.relative_jump(REBUILD_CONTINUATION);
    trampoline
}

unsafe extern "C" fn on_before_ship_list() {
    if let Err(payload) = std::panic::catch_unwind(|| load_subfolder_ships()) {
        if !PANICKED.swap(true, Ordering::Relaxed) {
            log::error!(
                "hf_ship_select: sub-folder ship loading panicked: {}",
                panic_message(&payload)
            );
        }
    }
}

fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(text) = payload.downcast_ref::<&str>() {
        (*text).to_string()
    } else if let Some(text) = payload.downcast_ref::<String>() {
        text.clone()
    } else {
        "unknown panic".to_string()
    }
}

/// Scans `Ships/` sub-directories and loads any new `.seria` design through the vanilla loader.
fn load_subfolder_ships() {
    if mem::pointer(LIB_SHIPS) == 0 {
        return;
    }

    let files = scan_subfolder_files(Path::new("Ships"));
    if files.is_empty() {
        return;
    }

    let mut loaded = loaded();
    let load: unsafe extern "C" fn(*const std::ffi::c_char) =
        unsafe { std::mem::transmute(SHIP_LOAD_SERIA) };
    for file in files {
        let key = file.rel_path.to_ascii_lowercase();
        if loaded.attempted.contains(&key) {
            continue;
        }
        loaded.attempted.insert(key);

        let Ok(path) = CString::new(file.rel_path.clone()) else {
            log::warn!("hf_ship_select: skipping unprintable ship path");
            continue;
        };

        let before = ui::last_child(mem::pointer(LIB_SHIPS));
        // SAFETY: `path` is a live NUL-terminated path in the game directory; the engine loader
        // attaches the design node to LIB_SHIPS on success.
        unsafe { load(path.as_ptr()) };
        let after = ui::last_child(mem::pointer(LIB_SHIPS));
        if after == 0 || after == before {
            log::warn!(
                "hf_ship_select: '{}' did not load into LIB_SHIPS (left untouched)",
                file.rel_path
            );
            continue;
        }

        // The vanilla loader leaves the battle TWR stat at zero; Fleet_RebuildShipListByValue
        // skips every design whose TWR is zero, so compute the stats before the list is built.
        let creature = first_child_owner(after);
        let mut twr = 0.0f32;
        if creature != 0 {
            let calculate: unsafe extern "C" fn(usize, u8, u8) =
                unsafe { std::mem::transmute(CREATURE_CALCULATE_STATS) };
            // SAFETY: `creature` is the freshly loaded design's root Creature on the game thread.
            unsafe { calculate(creature, 0, 0) };
            twr = mem::f32_or(creature + CREATURE_BATTLE_TWR, 0.0);
        }
        log::info!(
            "hf_ship_select: loaded '{}' (folder '{}') as node {after:#x}, creature {creature:#x} '{}' twr={twr:.2}",
            file.rel_path,
            file.folder,
            creature_name(creature)
        );
        loaded.node_folder.insert(after, file.folder);
    }
}

/// Recursively finds `.seria` files inside sub-directories of `dir` (never its top level).
fn scan_subfolder_files(dir: &Path) -> Vec<SubfolderFile> {
    let mut result = Vec::new();
    if !dir.is_dir() {
        return result;
    }
    collect_subfolder_files(dir, "", 0, &mut result);
    result.sort_by(|a, b| {
        a.rel_path
            .to_ascii_lowercase()
            .cmp(&b.rel_path.to_ascii_lowercase())
            .then_with(|| a.rel_path.cmp(&b.rel_path))
    });
    result
}

fn collect_subfolder_files(
    dir: &Path,
    rel_folder: &str,
    depth: usize,
    out: &mut Vec<SubfolderFile>,
) {
    if depth > 8 {
        return;
    }
    let Ok(read) = std::fs::read_dir(dir) else {
        return;
    };

    let mut entries: Vec<_> = read.flatten().collect();
    entries.sort_by_key(|entry| entry.file_name());

    for entry in entries {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };

        if file_type.is_dir() && !file_type.is_symlink() {
            let next_folder = if rel_folder.is_empty() {
                name
            } else {
                format!("{rel_folder}/{name}")
            };
            collect_subfolder_files(&entry.path(), &next_folder, depth + 1, out);
        } else if file_type.is_file() && rel_folder.len() > 0 && has_seria_suffix(&name) {
            out.push(SubfolderFile {
                folder: rel_folder.to_string(),
                rel_path: format!("Ships/{rel_folder}/{name}"),
            });
        }
    }
}

/// Root `Creature` of a loaded design node (owner of its first child), or zero.
fn first_child_owner(node: usize) -> usize {
    if node == 0 || !mem::readable(node + NODE_CHILDREN_COUNT, 8) {
        return 0;
    }
    if mem::u64_or(node + NODE_CHILDREN_COUNT, 0) == 0 {
        return 0;
    }
    let header = mem::pointer(node + NODE_CHILDREN_HEADER);
    if header == 0 {
        return 0;
    }
    let first = mem::pointer(header);
    if first == 0 {
        return 0;
    }
    let data = mem::pointer(first + 0x10);
    if data == 0 {
        return 0;
    }
    mem::pointer(data + NODE_OWNER)
}

/// Reads an engine `EscadraName` (`ptr/ss0, len, cap`) as raw single-byte engine bytes.
fn read_escadra_bytes(address: usize) -> Vec<u8> {
    if !mem::readable(address, 0x20) {
        return Vec::new();
    }
    let length = mem::u64_or(address + 0x10, 0) as usize;
    if length == 0 || length > 256 {
        return Vec::new();
    }
    let capacity = mem::u64_or(address + 0x18, 0) as usize;
    let buffer = if capacity < 16 {
        address
    } else {
        mem::pointer(address)
    };
    if buffer == 0 || !mem::readable(buffer, length) {
        return Vec::new();
    }
    // SAFETY: just proved readable for `length` bytes.
    unsafe { std::slice::from_raw_parts(buffer as *const u8, length) }.to_vec()
}

/// Reads an engine `EscadraName` into a lossy string for logs.
fn read_escadra_string(address: usize) -> String {
    String::from_utf8_lossy(&read_escadra_bytes(address)).into_owned()
}

fn creature_name(creature: usize) -> String {
    if creature == 0 {
        String::new()
    } else {
        read_escadra_string(creature + CREATURE_SHIP_NAME)
    }
}

/// Collects the sort values of one ship card from its linked node and root creature.
fn ship_key(gui: usize, node: usize) -> sort::ShipKey {
    let creature = first_child_owner(node);
    if creature == 0 || !mem::readable(creature + CREATURE_PRICE, 8) {
        return sort::ShipKey {
            gui,
            name: Vec::new(),
            price: 0.0,
            mass: 0.0,
            twr: 0.0,
            role: 0,
        };
    }

    let name = sort::fold_name(&read_escadra_bytes(creature + CREATURE_SHIP_NAME));
    let price = mem::f32_or(creature + CREATURE_PRICE, 0.0);
    let mass = mem::f32_or(creature + CREATURE_MASS, 0.0);
    let twr = mem::f32_or(creature + CREATURE_BATTLE_TWR, 0.0);
    let role_code: unsafe extern "C" fn(usize) -> i32 =
        unsafe { std::mem::transmute(CREATURE_GET_ROLE_CLASS_CODE) };
    // SAFETY: `creature` is a live root Creature on the game thread.
    let role = unsafe { role_code(creature) };
    sort::ShipKey {
        gui,
        name,
        price,
        mass,
        twr,
        role,
    }
}

fn has_seria_suffix(name: &str) -> bool {
    name.len() > 6 && name[name.len() - 6..].eq_ignore_ascii_case(".seria")
}

fn display_folder(folder: &str) -> &str {
    folder.rsplit('/').next().unwrap_or(folder)
}

fn parent_folder(folder: &str) -> String {
    match folder.rfind('/') {
        Some(index) => folder[..index].to_string(),
        None => String::new(),
    }
}

fn folder_markup(folder: &str, count: usize) -> Vec<u8> {
    let title = display_folder(folder).to_uppercase();
    let noun = if count == 1 { "SHIP" } else { "SHIPS" };
    format!(
        "{{font=dinpro_30_black}}{{align=2}}{{max=340}}{{color=4294967295}}{title}@10{{font=dinpro_18_med}}FOLDER - {count} {noun}"
    )
    .into_bytes()
}

const BACK_MARKUP: &[u8] =
    b"{font=dinpro_30_black}{align=2}{max=340}{color=4294967295}BACK@10{font=dinpro_18_med}UP ONE LEVEL";

/// Grid slot (row-major, three columns), world space.
fn slot_world(slot: usize) -> (f32, f32) {
    let column = (slot % COLS) as f32;
    let row = (slot / COLS) as f32;
    (GRID_X0 + column * GRID_STEP_X, GRID_Y0 + row * GRID_STEP_Y)
}

/// Screen-space position (centre-origin virtual 1920x1080 frame) of a world coordinate.
fn world_screen(world_x: f32, world_y: f32, camera_x: f32, camera_y: f32, zoom: f32) -> (f32, f32) {
    ((world_x - camera_x) * zoom, (world_y - camera_y) * zoom)
}

/// Screen-space position (centre-origin virtual 1920x1080 frame) of a grid slot.
fn slot_screen(slot: usize, camera_x: f32, camera_y: f32, zoom: f32) -> (f32, f32) {
    let (world_x, world_y) = slot_world(slot);
    world_screen(world_x, world_y, camera_x, camera_y, zoom)
}

fn camera() -> (f32, f32, f32) {
    (
        mem::f32_or(TARGET_SCREEN_X, 0.0),
        mem::f32_or(TARGET_SCREEN_Y, 0.0),
        mem::f32_or(ZOOM_LEVEL, PRESELECT_ZOOM),
    )
}

fn sort_key_screen() -> (f32, f32) {
    let (camera_x, camera_y, zoom) = camera();
    world_screen(SORT_KEY_WORLD_X, SORT_WORLD_Y, camera_x, camera_y, zoom)
}

fn sort_dir_screen() -> (f32, f32) {
    let (camera_x, camera_y, zoom) = camera();
    world_screen(SORT_DIR_WORLD_X, SORT_WORLD_Y, camera_x, camera_y, zoom)
}

/// Runs once per frame while the preselect screen is shown (before the scroll bar sync).
pub(crate) fn tick() {
    let result = std::panic::catch_unwind(|| {
        // SAFETY: called on the game thread inside the preselect screen tick.
        unsafe { tick_inner() };
    });
    if result.is_err() && !PANICKED.swap(true, Ordering::Relaxed) {
        log::error!("hf_ship_select: folder tick panicked; folder view stops updating");
    }
}

unsafe fn tick_inner() {
    let done = ui::find(DONE_NAME);
    if done == 0 {
        on_screen_closed();
        return;
    }
    let Some(elements) = ui::all_elements() else {
        return;
    };

    // Every ship card of this screen instance, active or hidden by our own view.
    let mut cards: Vec<(usize, usize)> = Vec::new();
    for &element in &elements {
        if ui::name_is(element, CARD_NAME) {
            cards.push((element, ui::card_node(element)));
        }
    }
    if cards.is_empty() {
        return;
    }

    let mut screen = screen();
    if !screen.active || screen.done != done || screen.cards != cards {
        start_screen(&mut screen, done, cards, &elements);
    }

    if let Some(nav) = screen.pending_nav.take() {
        match nav {
            Nav::Enter(folder) => screen.current = folder,
            Nav::Up => screen.current = parent_folder(&screen.current),
        }
        screen.layout_dirty = true;
        screen.reset_requested = true;
        log::info!(
            "hf_ship_select: folder view -> {}",
            if screen.current.is_empty() {
                "<root>"
            } else {
                &screen.current
            }
        );
    }

    if screen.layout_dirty {
        apply_layout(&mut screen);
    }
    position_overlay_cards(&mut screen);
}

/// Number of tiles (ship cards + folder cards + back card) in the current view.
pub(crate) fn tile_count() -> usize {
    screen().tiles
}

/// True once after a folder navigation: the scroll bar resets to the top row.
pub(crate) fn take_view_reset() -> bool {
    std::mem::take(&mut screen().reset_requested)
}

/// Called by the scroll bar tick when the preselect screen is gone.
pub(crate) fn on_screen_closed() {
    let mut screen = screen();
    if screen.active {
        if crate::config::verbose() {
            log::info!("hf_ship_select: preselect screen closed; folder view reset");
        }
        *screen = Screen::default();
    }
}

fn start_screen(screen: &mut Screen, done: usize, cards: Vec<(usize, usize)>, elements: &[usize]) {
    // An in-place rebuild can leave the previous screen's overlay cards behind; hide them.
    for card in &screen.folder_cards {
        if elements.contains(&card.gui) {
            ui::hide(card.gui);
        }
    }
    if screen.back_gui != 0 && elements.contains(&screen.back_gui) {
        ui::hide(screen.back_gui);
    }
    for gui in [screen.sort_key_gui, screen.sort_dir_gui] {
        if gui != 0 && elements.contains(&gui) {
            ui::hide(gui);
        }
    }

    let generation = GENERATION.fetch_add(1, Ordering::Relaxed) + 1;
    let missing = cards.iter().filter(|(_, node)| *node == 0).count();
    log::info!(
        "hf_ship_select: preselect screen detected (cards={}, unlinked={missing}, generation={generation})",
        cards.len()
    );
    *screen = Screen {
        active: true,
        done,
        cards,
        layout_dirty: true,
        generation,
        ..Screen::default()
    };
}

/// Recomputes the current view: card visibility, card slots and folder card elements.
fn apply_layout(screen: &mut Screen) {
    let loaded = loaded();
    let mut card_folder: HashMap<usize, String> = HashMap::new();
    let mut folder_totals: HashMap<String, usize> = HashMap::new();

    for &(gui, node) in &screen.cards {
        let folder = loaded.node_folder.get(&node).cloned().unwrap_or_default();
        if !folder.is_empty() {
            let mut prefix = String::new();
            for part in folder.split('/') {
                if !prefix.is_empty() {
                    prefix.push('/');
                }
                prefix.push_str(part);
                *folder_totals.entry(prefix.clone()).or_insert(0) += 1;
            }
        }
        card_folder.insert(gui, folder);
    }
    let loaded_total = loaded.node_folder.len();
    drop(loaded);
    let mapped_cards = card_folder
        .values()
        .filter(|folder| !folder.is_empty())
        .count();

    let current = screen.current.clone();
    let mut subfolders: Vec<String> = folder_totals
        .keys()
        .filter(|folder| parent_folder(folder) == current)
        .cloned()
        .collect();
    subfolders.sort_by(|a, b| {
        a.to_lowercase()
            .cmp(&b.to_lowercase())
            .then_with(|| a.cmp(b))
    });

    // Tile ordering: BACK (inside a folder), sub-folder cards, then this folder's ships.
    let mut slot = 0usize;
    screen.back_slot = if current.is_empty() {
        None
    } else {
        let index = slot;
        slot += 1;
        Some(index)
    };

    let mut folder_slots: HashMap<String, usize> = HashMap::new();
    for folder in &subfolders {
        folder_slots.insert(folder.clone(), slot);
        slot += 1;
    }

    let mut ship_slots: HashMap<usize, usize> = HashMap::new();
    let mut members: Vec<sort::ShipKey> = Vec::new();
    for &(gui, node) in &screen.cards {
        if card_folder
            .get(&gui)
            .is_some_and(|folder| *folder == current)
        {
            members.push(ship_key(gui, node));
        }
    }
    let order = sort::current();
    sort::sort_ships(&mut members, order);
    for member in &members {
        ship_slots.insert(member.gui, slot);
        slot += 1;
    }
    screen.tiles = slot;

    // Ship cards: show and place this view's members, hide the rest.
    let all_guis: Vec<usize> = screen.cards.iter().map(|(gui, _)| *gui).collect();
    for gui in all_guis {
        if let Some(&ship_slot) = ship_slots.get(&gui) {
            show_subtree(screen, gui);
            let (x, y) = slot_world(ship_slot);
            ui::set_body_position(gui, x, y);
        } else {
            hide_subtree(screen, gui);
        }
    }

    // Folder cards for the sub-folders of this view (created on first display).
    let vtable = CARD_VTABLE.load(Ordering::Acquire);
    for folder in &subfolders {
        let existing = screen
            .folder_cards
            .iter()
            .position(|card| card.folder == *folder);
        if existing.is_none() {
            let index = screen.folder_cards.len();
            let name = format!("HF_SHIP_FOLDER_G{}_{index:02}\0", screen.generation);
            let count = folder_totals.get(folder).copied().unwrap_or(0);
            let markup = folder_markup(folder, count);
            let built = unsafe {
                ui::build_card(
                    name.as_bytes(),
                    FOLDER_FRAME,
                    &markup,
                    0.0,
                    0.0,
                    CARD_WIDTH,
                    CARD_HEIGHT,
                    vtable,
                )
            };
            if let Some(gui) = built {
                hide_subtree(screen, gui);
                screen.folder_cards.push(FolderCard {
                    gui,
                    folder: folder.clone(),
                    slot: None,
                    last_x: f32::NAN,
                    last_y: f32::NAN,
                });
            } else {
                log::error!("hf_ship_select: could not build folder card for '{folder}'");
            }
        }
    }

    let folder_actions: Vec<(usize, Option<usize>)> = screen
        .folder_cards
        .iter()
        .map(|card| (card.gui, folder_slots.get(&card.folder).copied()))
        .collect();
    for (gui, folder_slot) in folder_actions {
        if folder_slot.is_some() {
            show_subtree(screen, gui);
        } else {
            hide_subtree(screen, gui);
        }
    }
    for card in &mut screen.folder_cards {
        card.slot = folder_slots.get(&card.folder).copied();
    }

    // Back card: built once per screen instance, shown inside any folder.
    if screen.back_slot.is_some() {
        if screen.back_gui == 0 {
            let name = format!("HF_SHIP_BACK_G{}\0", screen.generation);
            let built = unsafe {
                ui::build_card(
                    name.as_bytes(),
                    BACK_FRAME,
                    BACK_MARKUP,
                    0.0,
                    0.0,
                    CARD_WIDTH,
                    CARD_HEIGHT,
                    vtable,
                )
            };
            if let Some(gui) = built {
                hide_subtree(screen, gui);
                screen.back_gui = gui;
            } else {
                log::error!("hf_ship_select: could not build the back card");
            }
        }
        if screen.back_gui != 0 {
            show_subtree(screen, screen.back_gui);
        }
    } else if screen.back_gui != 0 {
        hide_subtree(screen, screen.back_gui);
    }

    // Sort control: a key button and a direction button anchored in world space so they scroll
    // with the desk instead of staying fixed on the monitor.
    if screen.sort_key_gui == 0 {
        let name = format!("HF_SHIP_SORT_KEY_G{}\0", screen.generation);
        let markup = sort::key_button_markup(order);
        let (x, y) = sort_key_screen();
        let built = unsafe {
            ui::build_button(
                name.as_bytes(),
                &markup,
                x,
                y,
                SORT_KEY_WIDTH,
                SORT_BUTTON_HEIGHT,
                vtable,
            )
        };
        if let Some(gui) = built {
            screen.sort_key_gui = gui;
            screen.sort_key_last_x = x;
            screen.sort_key_last_y = y;
        } else {
            log::error!("hf_ship_select: could not build the sort key button");
        }
    }
    if screen.sort_dir_gui == 0 {
        let name = format!("HF_SHIP_SORT_DIR_G{}\0", screen.generation);
        let markup = sort::direction_button_markup(order);
        let (x, y) = sort_dir_screen();
        let built = unsafe {
            ui::build_button(
                name.as_bytes(),
                &markup,
                x,
                y,
                SORT_DIR_WIDTH,
                SORT_BUTTON_HEIGHT,
                vtable,
            )
        };
        if let Some(gui) = built {
            screen.sort_dir_gui = gui;
            screen.sort_dir_last_x = x;
            screen.sort_dir_last_y = y;
        } else {
            log::error!("hf_ship_select: could not build the sort direction button");
        }
    }
    if screen.sort_labels != Some(order) {
        if screen.sort_key_gui != 0 {
            let markup = sort::key_button_markup(order);
            unsafe { ui::set_label(screen.sort_key_gui, &markup, SORT_BUTTON_HEIGHT) };
        }
        if screen.sort_dir_gui != 0 {
            let markup = sort::direction_button_markup(order);
            unsafe { ui::set_label(screen.sort_dir_gui, &markup, SORT_BUTTON_HEIGHT) };
        }
        screen.sort_labels = Some(order);
    }

    if mapped_cards == 0 && loaded_total > 0 {
        log::warn!(
            "hf_ship_select: {loaded_total} sub-folder ship(s) loaded but none of the {} cards links to them",
            screen.cards.len()
        );
    }

    if crate::config::verbose() {
        log::info!(
            "hf_ship_select: view '{}' applied (tiles={}, folders={}, ships={}, back={}, sort={:?}, mapped_cards={mapped_cards}/{loaded_total})",
            if current.is_empty() {
                "<root>"
            } else {
                &current
            },
            screen.tiles,
            subfolders.len(),
            ship_slots.len(),
            screen.back_slot.is_some(),
            order
        );
    }

    screen.layout_dirty = false;
}

/// Keeps the screen-space overlay cards and sort buttons aligned with the scrolled desk.
fn position_overlay_cards(screen: &mut Screen) {
    let (camera_x, camera_y, zoom) = camera();

    for card in &mut screen.folder_cards {
        let Some(slot) = card.slot else {
            continue;
        };
        let (x, y) = slot_screen(slot, camera_x, camera_y, zoom);
        if !close(card.last_x, x) || !close(card.last_y, y) {
            ui::place_card(card.gui, x, y);
            card.last_x = x;
            card.last_y = y;
        }
    }

    if let (Some(slot), gui) = (screen.back_slot, screen.back_gui) {
        if gui != 0 {
            let (x, y) = slot_screen(slot, camera_x, camera_y, zoom);
            if !close(screen.back_last_x, x) || !close(screen.back_last_y, y) {
                ui::place_card(gui, x, y);
                screen.back_last_x = x;
                screen.back_last_y = y;
            }
        }
    }

    if screen.sort_key_gui != 0 {
        let (x, y) = world_screen(SORT_KEY_WORLD_X, SORT_WORLD_Y, camera_x, camera_y, zoom);
        if !close(screen.sort_key_last_x, x) || !close(screen.sort_key_last_y, y) {
            ui::place_card(screen.sort_key_gui, x, y);
            screen.sort_key_last_x = x;
            screen.sort_key_last_y = y;
        }
    }
    if screen.sort_dir_gui != 0 {
        let (x, y) = world_screen(SORT_DIR_WORLD_X, SORT_WORLD_Y, camera_x, camera_y, zoom);
        if !close(screen.sort_dir_last_x, x) || !close(screen.sort_dir_last_y, y) {
            ui::place_card(screen.sort_dir_gui, x, y);
            screen.sort_dir_last_x = x;
            screen.sort_dir_last_y = y;
        }
    }
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() <= 0.01
}

fn show_subtree(screen: &mut Screen, gui: usize) {
    for element in ui::subtree(gui) {
        if let Some(original) = screen.saved_states.remove(&element) {
            ui::set_state(element, original);
        } else if ui::state(element) != Some(SHOWN) {
            ui::set_state(element, SHOWN);
        }
    }
}

fn hide_subtree(screen: &mut Screen, gui: usize) {
    for element in ui::subtree(gui) {
        let current = ui::state(element).unwrap_or(0);
        if current != 0 {
            screen.saved_states.insert(element, current);
            ui::set_state(element, 0);
        }
    }
}

/// Click handler installed in the copied Gui vtable (+0x108) for folder and back cards.
///
/// `Map_HandleMouseInput` calls it as `(this, button, inputRecord)` on mouse-button release.
unsafe extern "C" fn on_card_click(gui: usize, button: i32, _ctx: usize) -> bool {
    let handled = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if button != 1 || gui == 0 {
            return false;
        }
        // Only act on our own overlay elements; other elements cannot carry this vtable.
        if !ui::name_starts_with(gui, FOLDER_PREFIX)
            && !ui::name_starts_with(gui, BACK_PREFIX)
            && !ui::name_starts_with(gui, SORT_KEY_PREFIX)
            && !ui::name_starts_with(gui, SORT_DIR_PREFIX)
        {
            return false;
        }

        let mut screen = screen();
        if !screen.active {
            return false;
        }
        if screen.sort_key_gui != 0 && gui == screen.sort_key_gui {
            let current = sort::current();
            let next = current.with_key(current.key().next());
            sort::set_current(next);
            screen.layout_dirty = true;
            screen.reset_requested = true;
            log::info!("hf_ship_select: sort key button -> {next:?}");
            return true;
        }
        if screen.sort_dir_gui != 0 && gui == screen.sort_dir_gui {
            let current = sort::current();
            let next = current.toggled_direction();
            sort::set_current(next);
            screen.layout_dirty = true;
            screen.reset_requested = true;
            log::info!("hf_ship_select: sort direction button -> {next:?}");
            return true;
        }
        if screen.back_gui != 0 && gui == screen.back_gui {
            screen.pending_nav = Some(Nav::Up);
            log::info!("hf_ship_select: BACK card clicked");
            return true;
        }
        if let Some(card) = screen.folder_cards.iter().find(|card| card.gui == gui) {
            log::info!("hf_ship_select: folder card clicked: '{}'", card.folder);
            screen.pending_nav = Some(Nav::Enter(card.folder.clone()));
            return true;
        }
        false
    }))
    .unwrap_or(false);

    handled
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rebuild_hook_site_and_stolen_bytes_match_the_v163_build() {
        assert_eq!(REBUILD_SITE, 0x140216f00);
        assert_eq!(REBUILD_STOLEN, [0x48, 0x89, 0x5c, 0x24, 0x08]);
        assert_eq!(REBUILD_CONTINUATION, REBUILD_SITE + REBUILD_STOLEN.len());
    }

    #[test]
    fn the_vtable_click_slot_is_the_gui_handle_click_slot() {
        assert_eq!(CLICK_SLOT, 0x108);
        assert_eq!(GUI_VTABLE, 0x140360ed8);
        assert_eq!(CLICK_SLOT % 8, 0);
        assert!(GUI_VTABLE_LEN > CLICK_SLOT);
    }

    #[test]
    fn folder_paths_map_to_display_names_and_parents() {
        assert_eq!(display_folder("Heavy"), "Heavy");
        assert_eq!(display_folder("Heavy/Light"), "Light");
        assert_eq!(parent_folder(""), "");
        assert_eq!(parent_folder("Heavy"), "");
        assert_eq!(parent_folder("Heavy/Light"), "Heavy");
    }

    #[test]
    fn seria_suffix_matching_is_case_insensitive() {
        assert!(has_seria_suffix("Equinox.seria"));
        assert!(has_seria_suffix("Equinox.SERIA"));
        assert!(!has_seria_suffix(".seria"));
        assert!(!has_seria_suffix("Equinox.png"));
        assert!(!has_seria_suffix("seria"));
    }

    #[test]
    fn grid_slots_follow_the_vanilla_card_layout() {
        let (x0, y0) = slot_world(0);
        assert!((x0 - -18.285_696).abs() < 1e-4);
        assert!((y0 - -28.5714).abs() < 1e-3);
        let (x1, y1) = slot_world(1);
        assert!((x1 - x0 - 55.714_23).abs() < 1e-4);
        assert!((y1 - y0).abs() < 1e-5);
        let (x3, y3) = slot_world(3);
        assert!((x3 - x0).abs() < 1e-4);
        assert!((y3 - y0 - 35.714_25).abs() < 1e-4);
    }

    #[test]
    fn folder_cards_are_screen_space_multiples_of_zoom() {
        // At scroll row 0 and zoom 7 the vanilla card centre maps to screen (-128, -200), i.e.
        // 832 px from the left and 340 px from the top of the 1920x1080 virtual frame.
        let (x, y) = slot_screen(0, 0.0, 0.0, 7.000_007);
        assert!((x - -128.0).abs() < 0.01);
        assert!((y - -200.0).abs() < 0.01);
        let (_, y_row) = slot_screen(3, 0.0, 0.0, 7.000_007);
        assert!((y_row - 50.0).abs() < 0.01);
    }

    #[test]
    fn folder_markup_names_the_folder_and_count() {
        let markup = folder_markup("Heavy/Light", 1);
        let text = String::from_utf8(markup).unwrap();
        assert!(text.contains("LIGHT@10"));
        assert!(text.contains("FOLDER - 1 SHIP"));
        assert!(!text.contains("SHIPS"));
    }

    #[test]
    fn the_role_class_code_is_the_v163_creature_classifier() {
        assert_eq!(CREATURE_GET_ROLE_CLASS_CODE, 0x1400712d0);
    }

    #[test]
    fn sort_button_identifiers_are_ours_and_never_preselect() {
        assert_eq!(SORT_KEY_PREFIX, b"HF_SHIP_SORT_KEY");
        assert_eq!(SORT_DIR_PREFIX, b"HF_SHIP_SORT_DIR");
        assert!(!SORT_KEY_PREFIX.starts_with(b"PRESELECT"));
        assert!(!SORT_DIR_PREFIX.starts_with(b"PRESELECT"));
    }

    #[test]
    fn sort_buttons_sit_between_the_caption_and_the_card_grid_and_scroll_with_the_desk() {
        // Top-left pixels in the 1920x1080 frame at scroll row 0: caption ends at y=177, first card
        // row starts at y=223.5; the buttons occupy y=182..218 and x=575..865.
        let (key_x, key_y) = world_screen(SORT_KEY_WORLD_X, SORT_WORLD_Y, 0.0, 0.0, PRESELECT_ZOOM);
        let (dir_x, dir_y) = world_screen(SORT_DIR_WORLD_X, SORT_WORLD_Y, 0.0, 0.0, PRESELECT_ZOOM);
        let key_top = 540.0 + key_y - SORT_BUTTON_HEIGHT * 0.5;
        let dir_top = 540.0 + dir_y - SORT_BUTTON_HEIGHT * 0.5;
        assert!((key_top - 182.0).abs() < 0.01);
        assert!((dir_top - 182.0).abs() < 0.01);
        let key_left = 960.0 + key_x - SORT_KEY_WIDTH * 0.5;
        let dir_right = 960.0 + dir_x + SORT_DIR_WIDTH * 0.5;
        assert!((key_left - 575.0).abs() < 0.01);
        assert!((dir_right - 865.0).abs() < 0.01);
        assert!(key_top + SORT_BUTTON_HEIGHT <= 223.5);
        assert!(dir_right <= 960.0);

        // Scrolling moves the camera down one row; the buttons move up with the cards, staying at
        // the same world position on the desk.
        let scaled = |x: f32, y: f32, camera: f32| world_screen(x, y, 0.0, camera, PRESELECT_ZOOM);
        let (_, scrolled_y) = scaled(SORT_KEY_WORLD_X, SORT_WORLD_Y, GRID_STEP_Y);
        assert!((scrolled_y - (key_y - GRID_STEP_Y * PRESELECT_ZOOM)).abs() < 0.01);
        let (_, card_y) = slot_screen(0, 0.0, GRID_STEP_Y, PRESELECT_ZOOM);
        let (_, card_y0) = slot_screen(0, 0.0, 0.0, PRESELECT_ZOOM);
        assert!((card_y - card_y0 - (scrolled_y - key_y)).abs() < 0.01);
    }
}
