# hf_ship_select - design notes

Steam 1.163, image base `0x140000000`.

## The pre-campaign ship selection screen

The screen is the `SCR_PRESELECT` level script (`Preselect.seria`).
`Scene_UpdateLevelScript` state 0 builds the screen through `Preselect_BuildShipCardScreen` (`0x1401c0dc0`): background pages `PRESELECT_BACK`, caption `PRESELECT_CAPTION`, hint art `PRESELECT_SCROLL`, left `PRESELECT_SELECTED` panel with `PRESELECT_DONE` / `PRESELECT_HARD`, and `PRESELECT_CARD` elements from `displayShipCards`.
Cards are world-space GUI bodies at zoom `7.000007`: 3 columns, `55.71423` world units apart, one row every `35.71425` world units (`250` screen pixels), first row centre at world y `-28.5714` (`340` screen pixels from the top).
The right margin between the card grid and the screen edge has the vertical `preselect_scroll` text art (`PRESELECT_SCROLL`, world x `126`, y `8.4286`, 53x415 px).
Scrolling currently moves the map camera target `TARGET_SCREEN_Y` (`0x148075cec`) through the vanilla map pan controls.

## Hook

- Site `0x1402b1d2e` in `Scene_UpdateLevelScript`: `CALL 0x140213fc0` (`Gui_CreateBlackOverlay`) inside the `SCR_PRESELECT` state 1 tick, 5 bytes `e8 8d 22 f6 ff`, continuation `0x1402b1d33`.
- The trampoline runs `preserved_call(on_tick)`, then `absolute_call(0x140213fc0)` to replay the overlay call, then jumps to the continuation.
- The callback runs once per frame while the preselect screen is visible.

## Scroll bar

- Native `Slider` element created directly (CCU / `hf_extended_editor` recipe) with `Slider_Constructor` (`0x14012b4a0`), field writes and `Mesh`/`Gui_LoadAndInitElements` registration; attached under the current level root (`*0x147fc6f88`), stage `0x3c`, name `HF_SHIP_SELECT_SCROLLBAR`.
- Fields follow `List_BuildScrollList`'s `GL_LIST_SLIDER` except the art: `Slider_DrawTextGrids` (`0x140168c00`) can draw a full track (`barMedia`, from `m_backname_bar`) and a value-clipped fill (`mediaHandle`, from `backname`). The regular editor list reads as a solid green bar; probe1 copied the stock two-layer names and therefore exposed the grey `slider_std` track at low values. Probe2 sets `m_backname_bar = "slider_green"` (the full track, `barMedia` via `LoadGuiSlider`) and leaves `backname` empty (no fill), so the bar is solid `slider_green` at every scroll position; `m_is_float = 1`, `slideable = 1`, `clickable = 1`, `focusable = 1`, `m_render_value = 0`.
- Stage `0x3c`: above the stage-1 background pages/caption and level with the `PRESELECT_CARD` cards (no horizontal overlap), below the hover ship overview `SHIPDESC_MAIN` (stage `0x3d`, `descForHireShip` `0x140209d30`), the HUD panels (`0x41`) and `PRESELECT_HLP_ROLES` (`0x44`). The overview flyout therefore covers the scroll bar where they overlap.
- Placement: centre-origin screen coordinates in the virtual 1920x1080 frame, x `882`, y `60`, 15 x 820 (screen pixels), hiding `PRESELECT_SCROLL`.
- Range logic copied from the editor list (`List_AddItem` / `List_SetupSliderRows`): slider min `0`, max = `rows - 3` (three card rows fit the grid viewport), value = top visible row index. Camera target = `value * 35.71425` world units. Native drag (`Slider_DragValueToCursor` `0x14012e8d0`) updates the value; the per-frame tick maps it to `TARGET_SCREEN_Y`.
- Two-way sync: slider changes move the camera; changes to `TARGET_SCREEN_Y` from vanilla panning clamp to our range and move the slider.
- Mouse wheel: read from the mouse input-device record (`*(0x1439e9388) + 0x90`), one row per notch.

## Sub-folder cards (step 2)

Ships saved in sub-directories of `Ships/` (for example `Ships/Folder Test/msldrum.seria`) are loaded and shown as folder cards in the same card grid.

### Loading sub-folder ship designs

- Vanilla `PreLoadLibraries` (`0x140233710`) enumerates `Objects/Designs` and `Ships` only at the top level (`Profile_EnumerateSeriaFiles`, non-recursive) into one path vector, sorts it with `Sort_NameRecordRange`, then calls `Ship_LoadSeriaAndMarkPrize` (`0x1401b08a0`) for each path. `Ship_LoadSeriaAndMarkPrize` loads the `.seria`, assigns an id, runs the post-load virtuals (`relink`/`load`), marks the stock prize ships and appends the node to `LIB_SHIPS` (`0x143a13a70`) through its vtable `+0x50` add.
- `Fleet_RebuildShipListByValue` (`0x140216f00`) runs just before the preselect screen builds its cards (`Scene_UpdateLevelScript` state 0: `Fleet_RebuildShipListByValue` -> `Fleet_FindSevastopol` -> copy -> `Preselect_BuildShipCardScreen`). It walks `LIB_SHIPS` children, skips ships with `creature+0x1604 == 0`, filters with `Unlocks_TestOrSeedEvent`, stores price at `node+0xf8` and sorts (price ascending).
- Hook: entry of `Fleet_RebuildShipListByValue` (`0x140216f00`, first instruction `MOV [RSP+8], RBX` = `48 89 5c 24 08`, continuation `0x140216f05`). The entry trampoline pads `RSP` with `sub rsp, 8`, runs the callback, undoes the padding with `lea rsp, [rsp+8]`, replays the stolen instruction and jumps to the continuation.
- The callback scans `Ships/` recursively (sub-directories only, depth <= 8, no symlink dirs), and for every new `.seria` file (case-insensitive suffix, keyed by lowercased relative path) calls the vanilla `Ship_LoadSeriaAndMarkPrize` with a `Ships/<folder>/<file>.seria` path (forward slashes, as vanilla passes). The newly appended child of `LIB_SHIPS` (sentinel previous entry -> data) is recorded as `node -> relative folder` in a process-lifetime map. A file whose load does not add a child is skipped (left untouched) and not retried.
- After loading, the design's root `Creature` (owner of its first child, `node+0x100` -> first entry -> `+0x10` -> `+0xb8`) is passed to `Creature_CalculateStats` (`0x14007fcf0`, args `(creature, 0, 0)`). The vanilla loader does not run it, so `creature+0x1604` (battle TWR) stays zero for late-loaded designs, and `Fleet_RebuildShipListByValue` skips every design with `TWR == 0`; probe3 hit exactly that (ships loaded into `LIB_SHIPS` but `folders=0` in the view log) and probe4 adds the `Creature_CalculateStats` call. The load log prints node, creature, ship name and the resulting TWR.
- `Objects/Designs` is not scanned recursively (its `Test/` folder is only for the editor test screens); only `Ships/` sub-directories become folders. Top-level `Ships/*.seria` and `Objects/Designs/*.seria` belong to the root view.
- The main `Ships` `.seria` files are only migrated by `migrateShipDesigns` at the top level; sub-folder ships are not rewritten by the version migration and not copied into `Ships_backup`.

### Folder view in the grid

- No second hook on `Preselect_BuildShipCardScreen`: the vanilla screen builds all cards (including sub-folder ships) once, and the folder layer only toggles node state and moves cards.
- Every tick (from the scroll bar tick, so the preselect state 1 hook is unchanged) the folder layer collects every `PRESELECT_CARD` element from `GUI_ELEMENTS` (active or hidden) and reads its linked ship node from `Gui.gui_l1.target` (`card+0xbc0`). A changed `PRESELECT_DONE` pointer or card list means a new screen instance: overlay cards are hidden if still present, the view resets to the root folder and the overlay card generation increments.
- View rules: root view shows top-level folder cards (alphabetical, case-insensitive) then all ships without a folder (vanilla price order); inside a folder it shows the `BACK` card, then that folder's sub-folder cards, then its direct ships. A folder's count subtitle counts all ships below it (itself and nested folders).
- Cards of ships not in the current view are hidden together with their `Node` children (`+0x100` sentinel list); their previous states are saved in a per-screen map and restored on show, so any child state the vanilla game changes is preserved.
- Visible ship cards are moved to their new grid slot with `safeSetBodyPosition` (`0x1400521f0`, world coordinates `x = -18.285696 + col*55.71423`, `y = -28.5714 + row*35.71425`, 3 columns). The vanilla card links (hover overview, deck click) stay intact because the card elements are the same.
- Folder and back cards are fresh screen-space (`BODY_GUI = 1`) `Gui` elements attached to the level root (`*0x147fc6f88`) at stage `0x3c`, 380x233 px, `clickable = 1`, `focusable = 1`, `density = 0`, with the vanilla card frames (`shipcard_green` for folders, `shipcard_red` for back), a 380x233 mesh/hitbox, and rich-label markup (`{font=dinpro_30_black}{align=2}{max=340}NAME@10{font=dinpro_18_med}...`). They are built with the `hf_extended_editor`/`hf_manual` direct-Gui recipe (`GUI_DefaultConstructor`, field writes, `handleBodyMesh`, `Gui_LoadAndInitElements`, `NODE_ADD` to the root, `Body_AddSprite`, `resetGuiStrings` `0x14015cc30` to drop the constructor's default `gui_std*` button art, `Body_UpdateHudMarkers(gui,1)`, `GUI::Load`, `Gui_LayoutText` `0x1401636d0`; text vertical shift `(233 - text_height) * 0.5`).
- `focusable` (`+0xa38`) must be 1: `Scene_PickNodeAtScreenPoint` (`0x14021b240`) only scans the per-layer focus list (`0x143a531c0` + counts `0x143faa4c0`) filled by the per-frame `Body_UpdateHudMarkers(body, 0)` pass, and that pass adds a body only when `body->focusable != 0` (layer = `stage + 4*floor`). Probe4 built the card visible but unfocusable, so hover/click never reached it. `resetGuiStrings` must run after `GUI_DefaultConstructor` because the constructor assigns the default `gui_std`/`gui_std_focus`/`gui_std_click` distortion button behind the card frame.
- Identifiers: `HF_SHIP_FOLDER_G<generation>_<index>` and `HF_SHIP_BACK_G<generation>` (never `PRESELECT*`).
- Because they are screen-space elements, their position is recomputed each tick from the camera: `screen = (world - TARGET_SCREEN) * ZOOM_LEVEL` (`TARGET_SCREEN_X` `0x148075ce8`, `TARGET_SCREEN_Y` `0x148075cec`, `ZOOM_LEVEL` `0x1403c11c4` = `7.000007` in this scene); at scroll row 0 the first slot lands at screen centre-origin `(-128, -200)` = 832/340 px from the top-left.
- Click dispatch without a hook: the folder layer copies the game's `Gui` vtable (`0x140360ed8`, with the `-0x10`/`-0x8` RTTI words kept) and replaces slot `+0x108` (`GUI_HandleClick`; `Map_HandleMouseInput` `0x140186ad0` calls `[vtable+0x108](element, button, inputRecord)` on mouse-button release). Folder and back cards use that copied vtable; the handler only queues `Enter(folder)` or `Up` and the next tick applies the view. No `ClickFunc` hook is needed (so QoL's shared GUI host is untouched).
- The scroll bar counts grid tiles (`folders::tile_count()`, i.e. visible ship cards + folder cards + back card) instead of active `PRESELECT_CARD`s, updates the range when a view changes, and resets slider value/camera target to row 0 (`folders::take_view_reset()`) on folder navigation.

## Artifacts

- Public release `v0.1.0`: `release/Modloader/mods/hf_ship_select.dll` (435712 B, SHA-256 `C605F27795853E29EEE867A7416ECFBC40E0EF10A5A05BBF75063C05957CABB7`, identical to the play-verified probe5 build), `release/hf-ship-select-v0.1.0.zip`, repo `Duumvir-hf/hf-ship-select`.
- Probe5 play check: "works perfectly fine" (probe4 showed the folder card but it was unfocusable; probe5 fixed hover/click and removed the default `gui_std` button behind the card).
