//! How everything looks. A screen takes colours from [`palette`] and sizes from [`tokens`], never a number of its own.
//!
//! The kit's light or dark mode is the only switch. Both of its themes are ours, so whatever changes the mode, the
//! system, a setting or a test, changes our screens and the kit's components together.

mod fonts;
mod kit;
pub mod tokens;

use gpui_kit::{
    App, BoxShadow, FontFeatures, Subscription, Window,
    component::{ActiveTheme, Theme, ThemeMode},
    hsla, px,
};
use std::{rc::Rc, sync::Arc};
use tokens::{DARK, LIGHT, Palette};

/// Gives the kit our two themes. Call it after `gpui_kit::init`.
pub fn init(cx: &mut App) -> Result<(), serde_json::Error> {
    let installed = cx.text_system().all_font_names();
    let ui = fonts::ui(tokens::font::UI, &installed);
    let mono = fonts::mono(tokens::font::MONO, &installed);
    let light = kit::config(ThemeMode::Light, &LIGHT, &ui, mono.as_ref())?;
    let dark = kit::config(ThemeMode::Dark, &DARK, &ui, mono.as_ref())?;

    Theme::update(cx, |theme| {
        theme.light_theme = Rc::new(light);
        theme.dark_theme = Rc::new(dark);
        theme.motion.duration_fast = tokens::motion::FAST;
        theme.motion.duration_normal = tokens::motion::PANEL;
    });
    let mode = cx.theme().mode;
    Theme::change(mode, None, cx);
    Ok(())
}

/// The colours to draw with now.
pub fn palette(cx: &App) -> &'static Palette {
    if cx.theme().is_dark() { &DARK } else { &LIGHT }
}

/// For what was typed or came from a server, where `>=`, `->` and `//` have to look like what they are. GPUI's own list
/// leaves out `liga`, where some fonts keep theirs.
pub fn no_ligatures() -> FontFeatures {
    let off = ["calt", "liga", "clig", "dlig"].map(|feature| (feature.to_owned(), 0));
    FontFeatures(Arc::new(off.into()))
}

/// What lies over the window throws this in both themes, or nobody sees where it ends. It is `.pop` of the mockups.
pub fn shadow() -> Vec<BoxShadow> {
    let color = hsla(0., 0., 0., 0.18);
    vec![BoxShadow::new(px(0.), px(6.), color).blur_radius(px(18.))]
}

/// What stands over a neighbour that has its place beside it at other times. It is `.t-above` of the mockups.
pub fn over() -> Vec<BoxShadow> {
    let color = hsla(0., 0., 0., 0.24);
    vec![BoxShadow::new(px(0.), px(0.), color).blur_radius(px(18.))]
}

/// Light or dark as the system says, also when it changes while the window is open.
pub fn follow_system(window: &mut Window, cx: &mut App) -> Subscription {
    Theme::sync_system_appearance(Some(window), cx);
    window.observe_window_appearance(|window, cx| {
        Theme::sync_system_appearance(Some(window), cx);
    })
}
