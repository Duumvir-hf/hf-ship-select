# Changelog

## v0.1.0 - 2026-12-30

- First release.
- Adds a vertical scroll bar to the pre-campaign ship selection screen (solid green native slider, mouse wheel, vanilla panning sync, hides the vanilla scroll hint).
- Clamps scrolling to the card content (last row at the bottom visible row) instead of the vanilla page-texture edge.
- Ships saved in sub-directories of `Ships/` are loaded at screen open and shown as folder cards; clicking a folder shows its ships, its sub-folders and a `BACK` card.
- Folder cards use the vanilla card frame art; top-level ships, hover stats, deck selection and skirmish/preselect screens are unchanged.
- Optional verbose logging in `Modloader/config/ship_select.json`.
- 15 tests; `cargo fmt --check` clean.
- Steam 1.163 only.
- Release DLL `hf_ship_select.dll` (435712 B) sha256 `C605F27795853E29EEE867A7416ECFBC40E0EF10A5A05BBF75063C05957CABB7`.
