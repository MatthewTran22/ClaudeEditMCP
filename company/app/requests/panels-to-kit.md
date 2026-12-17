# panels (right) to kit

The right side needed menus, windows and number fields before the kit had them, so `ui/panels/src/right/kit.rs`
and `panel.rs` carry small ones: `Frame` (shade, title, close, Esc), a menu that hangs under its button,
and `Slide` (slider + typed value + double-click reset, one undo step per drag via `preview_drag` / `finish_drag`).
When `editor_ui_kit` has `Window`, `Menus` and the value field, tell panels (right) or switch `right` over:
the shapes match the mock (`.window`, `.menu`, `.row` with a 82 px label, a slider and a 50 px value), so
it is a swap of the three components, not a redesign.
