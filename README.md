# hf_ship_select

Improved pre-campaign ship selection for HighFleet Steam 1.163: a real scroll bar for the ship grid, sub-folder cards for ships saved in sub-directories of `Ships/`, and on-screen sort controls.

## Using

Put `hf_ship_select.dll` in `Modloader/mods` and `ship_select.json` in `Modloader/config`.
The release archive contains both.

## What it does

- The pre-campaign ship selection screen gets a vertical scroll bar on its right edge (solid green, native slider drag).
- Drag the bar to scroll through the ship cards; the mouse wheel scrolls one row per notch.
- Scrolling is clamped to the content: the last row of cards is the last visible row, instead of the vanilla page-texture edge that can leave the grid off-screen.
- The vanilla edge/keyboard panning still works and keeps the scroll bar in sync.
- The vanilla scroll hint art on the right is hidden while the real scroll bar is shown.
- Ships saved in sub-directories of `Ships/` show up as folder cards in the grid: click a folder card to show only that folder's ships (with its own sub-folders and a `BACK` card), click `BACK` to go up one level.
- Folder cards show the folder name and how many ships it contains; the scroll bar range follows the visible view.
- Top-level ships (including the stock designs) stay in the main grid; the folder layer only changes which cards are visible, so selecting ships, hover stats and the deck panel work as usual.
- Sub-folder ships are loaded at screen open through the game's own ship loader, so newly added or removed files under `Ships/` are picked up the next time the selection screen opens.
- Two sort buttons sit above the card grid and scroll with the desk: the left button cycles the sort key (`PRICE`, `NAME`, `MASS`, `TWR`, `ROLE`) and the right button toggles `ASC` / `DESC`.
- Sorting applies to the current view's ships (top-level ships in the main grid, direct ships inside a folder); folder cards stay alphabetical and `BACK` stays first.
- Changing the sort order resets the scroll bar to the top row; the chosen order persists for the session and starts from `sort_order` in the config.

## Configuration

`Modloader/config/ship_select.json`:

```json
{
  "verbose_logging": false,
  "sort_order": "price_asc"
}
```

| Key | Default | Meaning |
|---|---|---|
| `verbose_logging` | `false` | Log scroll bar creation, range changes, camera/slider syncing, loaded sub-folder ships and folder view changes. |
| `sort_order` | `"price_asc"` | Initial ship sort order. One of `price_asc`, `price_desc`, `name_asc`, `name_desc`, `mass_asc`, `mass_desc`, `twr_asc`, `twr_desc`, `role_asc`, `role_desc`; the on-screen buttons cycle it for the session. |

The file is created with defaults if it is missing.

## Limitations

- Steam 1.163 only.
- Only sub-directories of `Ships/` become folders (up to 8 levels deep); files directly in `Ships/` and the stock `Objects/Designs` ships stay in the main grid.
- Only the vanilla top-level `Ships/*.seria` files are migrated by the game's version conversion; sub-folder designs are loaded as they are.
- Folder and `BACK` cards have no hover highlight (they keep only the card frame and label).

## Building

```text
cargo test
cargo build --release
```

The build produces `target/release/hf_ship_select.dll`.

## License

MIT.
See `LICENSE`.
