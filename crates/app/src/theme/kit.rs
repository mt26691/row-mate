//! Our colours under the kit's names, so that the kit's own components look like ours.
//!
//! The kit does not complain about a colour it cannot read or that is not set: it takes its own default or derives one.
//! So the tests below check every name it knows. A new version of the kit with a new name fails them.

use super::tokens::{Color, Palette, radius, size};
use gpui_kit::{
    SharedString,
    component::{ThemeConfig, ThemeMode},
};
use serde_json::{Map, Value, json};

/// The kit sizes its controls in rem. At 16 its steps are our steps of `space`, and its buttons are 24 and 32 px high,
/// so this is the unit of the grid and not our text size. Text inherits `size::UI` from the shell.
const REM: f32 = 16.0;

/// The kit never draws the row that the cursor is on with more than 0.2 of a colour. This much of `human` looks like
/// `human_tint` on our surfaces.
const ROW_ALPHA: u8 = 0x22;

/// How strong the layer behind a dialog is, in percent, in light and in dark. The color is a token, and its description
/// says the strength, because a token cannot be seen through.
const VEIL: [u8; 2] = [22, 50];

/// The theme for one mode. Written as JSON, because the kit keeps some of its colours private and takes them only so.
pub(super) fn config(
    mode: ThemeMode,
    palette: &Palette,
    ui: &str,
    mono: Option<&SharedString>,
) -> Result<ThemeConfig, serde_json::Error> {
    let colors: Map<String, Value> = colors(mode, palette)
        .into_iter()
        .map(|(name, color)| (name.to_owned(), color.into()))
        .collect();
    serde_json::from_value(json!({
        "name": if mode.is_dark() { "Tandem dark" } else { "Tandem light" },
        "mode": mode,
        "font.size": REM,
        "font.family": ui,
        "mono_font.family": mono.map(|family| family.as_str()),
        "mono_font.size": size::BODY.as_f32(),
        "radius": radius::CONTROL.as_f32() as usize,
        "radius.lg": radius::CARD.as_f32() as usize,
        "shadow": false,
        "colors": colors,
        "highlight": highlight(palette),
    }))
}

/// Every name once, grouped by our colour.
fn colors(mode: ThemeMode, p: &Palette) -> Vec<(&'static str, String)> {
    let solid = [
        ("background", p.canvas),
        ("accordion.background", p.canvas),
        ("list.background", p.canvas),
        ("list.even.background", p.canvas),
        ("table.background", p.canvas),
        ("table.even.background", p.canvas),
        ("tab.active.background", p.canvas),
        // Text on a filled control. Each fill is at least 4.5:1 on the canvas, which design/build.mjs checks.
        ("danger.foreground", p.canvas),
        ("warning.foreground", p.canvas),
        ("success.foreground", p.canvas),
        ("info.foreground", p.canvas),
        ("title_bar.background", p.chrome),
        ("status_bar.background", p.chrome),
        ("sidebar.background", p.chrome),
        ("group_box.background", p.chrome),
        ("tab_bar.background", p.chrome),
        ("tab.background", p.chrome),
        ("list.head.background", p.chrome),
        ("table.head.background", p.chrome),
        ("table.foot.background", p.chrome),
        // Not `hover`, which marks white space in a cell. Under the pointer nobody would see it any more.
        ("table.hover.background", p.chrome),
        ("description_list.label.background", p.chrome),
        ("popover.background", p.raised),
        ("button.background", p.raised),
        ("slider.thumb.background", p.raised),
        ("switch.thumb.background", p.raised),
        ("accent.background", p.hover),
        ("muted.background", p.hover),
        ("secondary.background", p.hover),
        ("skeleton.background", p.hover),
        ("button.hover.background", p.hover),
        ("button.active.background", p.hover),
        ("list.hover.background", p.hover),
        ("sidebar.accent.background", p.hover),
        ("tab_bar.segmented.background", p.hover),
        // The kit draws these without a border, so they need a fill that shows. Our screens have plain buttons instead:
        // the word on them says what is dangerous.
        ("button.secondary.background", p.hover),
        ("button.secondary.hover.background", p.line),
        ("button.secondary.active.background", p.line),
        ("button.success.background", p.hover),
        ("button.success.hover.background", p.line),
        ("button.success.active.background", p.line),
        ("button.info.background", p.hover),
        ("button.info.hover.background", p.line),
        ("button.info.active.background", p.line),
        ("button.danger.background", p.error_tint),
        ("button.danger.hover.background", p.hover),
        ("button.danger.active.background", p.hover),
        ("button.warning.background", p.warning_tint),
        ("button.warning.hover.background", p.hover),
        ("button.warning.active.background", p.hover),
        ("border", p.line),
        ("sidebar.border", p.line),
        ("table.row.border", p.line),
        ("title_bar.border", p.line),
        ("status_bar.border", p.line),
        ("window.border", p.line),
        ("chart.grid", p.line),
        ("secondary.hover.background", p.line),
        ("secondary.active.background", p.line),
        ("input.border", p.line_strong),
        ("switch.background", p.line_strong),
        // What stands in an empty field, and what cannot be chosen in a menu.
        ("muted.foreground", p.text_3),
        ("foreground", p.text),
        ("accent.foreground", p.text),
        ("popover.foreground", p.text),
        ("group_box.foreground", p.text),
        ("secondary.foreground", p.text),
        ("button.foreground", p.text),
        ("button.secondary.foreground", p.text),
        ("button.success.foreground", p.text),
        ("button.info.foreground", p.text),
        ("tab.active.foreground", p.text),
        ("sidebar.foreground", p.text),
        ("sidebar.accent.foreground", p.text),
        ("tab.foreground", p.text_2),
        ("group_box.title.foreground", p.text_2),
        ("table.head.foreground", p.text_2),
        ("table.foot.foreground", p.text_2),
        ("description_list.label.foreground", p.text_2),
        // Green and the kit's blue for "info" have no meaning in our design: success is not coloured and blue is you.
        ("success.background", p.text_2),
        ("info.background", p.text_2),
        ("base.green", p.text_2),
        ("base.cyan", p.text_2),
        ("base.magenta", p.text_2),
        ("base.green.light", p.hover),
        ("base.cyan.light", p.hover),
        ("base.magenta.light", p.hover),
        ("primary.background", p.human),
        ("button.primary.background", p.human),
        ("sidebar.primary.background", p.human),
        ("caret", p.human),
        ("ring", p.human),
        ("drag.border", p.human),
        ("link", p.human),
        ("link.hover", p.human),
        ("link.active", p.human),
        ("list.active.border", p.human),
        ("table.active.border", p.human),
        ("list.highlight.foreground", p.human),
        ("progress.bar.background", p.human),
        ("slider.background", p.human),
        ("base.blue", p.human),
        ("selection.background", p.human_tint),
        ("base.blue.light", p.human_tint),
        ("primary.foreground", p.on_human),
        ("button.primary.foreground", p.on_human),
        ("sidebar.primary.foreground", p.on_human),
        ("danger.background", p.error),
        ("base.red", p.error),
        ("button.danger.foreground", p.error),
        ("base.red.light", p.error_tint),
        ("warning.background", p.warning),
        ("base.yellow", p.warning),
        ("button.warning.foreground", p.warning),
        ("base.yellow.light", p.warning_tint),
        ("scrollbar.thumb.background", p.quiet_mark),
        ("chart.5", p.quiet_mark),
        ("scrollbar.thumb.hover.background", p.text_3),
        ("chart.1", p.series_1),
        ("chart.bullish", p.series_1),
        ("chart.2", p.series_2),
        ("chart.3", p.series_3),
        ("chart.4", p.series_4),
        ("chart.bearish", p.error_mark),
    ];
    let row = format!("{}{ROW_ALPHA:02X}", p.human);
    let strength = VEIL[usize::from(mode.is_dark())];
    let veil = format!("{}{:02X}", p.veil, u16::from(strength) * 255 / 100);
    let see_through = [
        ("list.active.background", row.as_str()),
        ("table.active.background", row.as_str()),
        ("scrollbar.background", "#00000000"),
        ("overlay", veil.as_str()),
    ];
    let solid = solid.map(|(name, color)| (name, color.to_string()));
    let see_through = see_through.map(|(name, color)| (name, color.to_owned()));
    solid.into_iter().chain(see_through).collect()
}

/// The editor. What has no entry under `syntax` is drawn as plain text, which is what the design wants for names.
///
/// Colours for errors and warnings are missing on purpose. The kit compiles them out without its `tree-sitter` feature,
/// and with it they come from `base.red` and `base.yellow`.
fn highlight(p: &Palette) -> Value {
    let color = |color: Color| json!({ "color": color.to_string() });
    json!({
        "editor.background": p.canvas.to_string(),
        "editor.foreground": p.text.to_string(),
        // `hover` at 55 %, as in the mockups.
        "editor.active_line.background": format!("{}8C", p.hover),
        "editor.line_number": p.text_3.to_string(),
        "editor.active_line_number": p.text.to_string(),
        "editor.invisible": p.line_strong.to_string(),
        "syntax": {
            "boolean": color(p.syn_keyword),
            "comment": { "color": p.text_3.to_string(), "font_style": "italic" },
            "constant": color(p.syn_keyword),
            "keyword": { "color": p.syn_keyword.to_string(), "font_weight": 600 },
            "number": color(p.syn_number),
            "string": color(p.syn_string),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::{super::tokens, *};
    use std::collections::HashSet;

    /// Shades of a fill under the pointer. The design has none, and the kit makes them from the fill, which is ours.
    const DERIVED: [&str; 13] = [
        "primary.hover.background",
        "primary.active.background",
        "button.primary.hover.background",
        "button.primary.active.background",
        "danger.hover.background",
        "danger.active.background",
        "warning.hover.background",
        "warning.active.background",
        "success.hover.background",
        "success.active.background",
        "info.hover.background",
        "info.active.background",
        // A wash of `human` over the place where something can be dropped.
        "drop_target.background",
    ];

    const MODES: [(ThemeMode, &Palette); 2] = [
        (ThemeMode::Light, &tokens::LIGHT),
        (ThemeMode::Dark, &tokens::DARK),
    ];

    fn both() -> [ThemeConfig; 2] {
        MODES.map(|(mode, palette)| config(mode, palette, "Inter", None).unwrap())
    }

    #[test]
    fn the_veil_is_as_strong_as_the_design_says() {
        let design: Value =
            serde_json::from_str(include_str!("../../../../design/tokens.json")).unwrap();
        let said = design["color"]["veil"]["use"].as_str().unwrap();
        let [light, dark] = VEIL;
        let ours = format!("at {light} % in light and {dark} % in dark");
        assert!(said.contains(&ours), "{said}");
    }

    #[test]
    fn every_color_the_kit_knows_is_ours() {
        for config in both() {
            let known = serde_json::to_value(&config.colors).unwrap();
            let unset: Vec<&String> = known
                .as_object()
                .unwrap()
                .iter()
                .filter(|(name, color)| color.is_null() && !DERIVED.contains(&name.as_str()))
                .map(|(name, _)| name)
                .collect();
            assert!(
                unset.is_empty(),
                "the kit would pick its own color for {unset:?}"
            );
        }
    }

    #[test]
    fn the_kit_knows_every_name_we_set_and_each_is_set_once() {
        for (config, (mode, palette)) in both().iter().zip(MODES) {
            let (kit, mut seen) = (json!(config.colors), HashSet::new());
            for (name, color) in colors(mode, palette) {
                assert_eq!(kit[name], color, "{name}");
                assert!(seen.insert(name), "{name} is set twice");
            }
            let kit = json!(config.highlight);
            for name in highlight(palette).as_object().unwrap().keys() {
                assert!(!kit[name].is_null(), "the kit has no {name}");
            }
        }
    }
}
