//! Picks the first family of a font stack that this machine has.
//!
//! Necessary because GPUI draws an unknown family with a fallback of its own choice and says so only in the log.

use gpui_kit::SharedString;

/// The name under which GPUI finds the font of the system.
const SYSTEM: &str = ".SystemUIFont";

pub(super) fn ui(stack: &[&str], installed: &[String]) -> SharedString {
    stack
        .iter()
        .find_map(|family| match *family {
            "-apple-system" => cfg!(target_os = "macos").then(|| SYSTEM.into()),
            "system-ui" | "sans-serif" => Some(SYSTEM.into()),
            family => named(family, installed),
        })
        .unwrap_or_else(|| SYSTEM.into())
}

/// `None` leaves the choice to the kit, which looks for a font that has all letters equally wide.
pub(super) fn mono(stack: &[&str], installed: &[String]) -> Option<SharedString> {
    stack.iter().find_map(|family| named(family, installed))
}

fn named(family: &str, installed: &[String]) -> Option<SharedString> {
    installed
        .iter()
        .find(|name| *name == family)
        .map(|name| name.clone().into())
}

#[cfg(test)]
mod tests {
    use super::*;

    const UI: [&str; 4] = ["Segoe UI", "Inter", "system-ui", "sans-serif"];

    #[test]
    fn nothing_installed_gives_the_font_of_the_system() {
        assert_eq!(ui(&UI, &[]), SYSTEM);
        assert_eq!(ui(&["Inter"], &[]), SYSTEM);
        assert_eq!(mono(&["Menlo", "monospace"], &[]), None);
    }

    #[test]
    fn the_first_installed_family_wins() {
        let installed = ["DejaVu Sans Mono", "Inter", "Menlo"].map(String::from);
        assert_eq!(ui(&UI, &installed), "Inter");
        assert_eq!(ui(&["system-ui", "Inter"], &installed), SYSTEM);
        let stack = ["ui-monospace", "Menlo", "DejaVu Sans Mono"];
        assert_eq!(mono(&stack, &installed).unwrap(), "Menlo");
    }
}
