//! The generator behind `build/main.rs`. In a file of its own, so that the tests in `src/theme/tokens.rs` can call it.

use serde_json::{Map, Value};
use std::fmt::Write;

/// Names for the steps of `space`, which has only numbers. They stay when a number changes.
const SPACE: [&str; 6] = ["XS", "S", "M", "L", "XL", "XXL"];

/// Everything is checked against a fixed shape. A section nobody reads would be a token that changes nothing.
pub fn generate(json: &str) -> Result<String, String> {
    let root: Value = serde_json::from_str(json).map_err(|error| error.to_string())?;
    let root = object(&root, "the file")?;
    only(
        root,
        "the file",
        &["color", "space", "row", "radius", "type", "motion"],
    )?;
    let ty = section(root, "type")?;
    only(ty, "type", &["ui", "mono", "size", "line"])?;

    let mut out = String::new();
    palette(&mut out, section(root, "color")?)?;
    space(&mut out, get(root, "space")?)?;
    let pixels = |value: f64| format!("gpui_kit::Pixels = gpui_kit::px({value:?})");
    numbers(&mut out, "row", section(root, "row")?, pixels)?;
    numbers(&mut out, "radius", section(root, "radius")?, pixels)?;
    numbers(&mut out, "size", section(ty, "size")?, pixels)?;
    numbers(&mut out, "line", section(ty, "line")?, |value| {
        format!("f32 = {value:?}")
    })?;
    numbers(&mut out, "motion", section(root, "motion")?, |value| {
        format!("std::time::Duration = std::time::Duration::from_millis({value:.0})")
    })?;
    module(&mut out, "font", |out| {
        for name in ["ui", "mono"] {
            let families = families(get(ty, name)?, name)?;
            line(
                out,
                &format!("pub const {}: &[&str] = &{families:?};", constant(name)),
            );
        }
        Ok(())
    })?;
    Ok(out)
}

fn palette(out: &mut String, colors: &Map<String, Value>) -> Result<(), String> {
    let (mut fields, mut light, mut dark) = (String::new(), String::new(), String::new());
    for (name, color) in colors {
        let place = format!("color.{name}");
        let color = object(color, &place)?;
        only(color, &place, &["light", "dark", "use"])?;
        let meaning = text(get(color, "use")?, &place)?;
        let field = constant(name).to_lowercase();
        line(&mut fields, &format!("/// {meaning}\npub {field}: Color,"));
        for (values, theme) in [(&mut light, "light"), (&mut dark, "dark")] {
            let value = text(
                get(color, theme).map_err(|e| format!("{place}: {e}"))?,
                &place,
            )?;
            let digits = value
                .strip_prefix('#')
                .filter(|digits| digits.len() == 6)
                .and_then(|digits| u32::from_str_radix(digits, 16).ok())
                .ok_or_else(|| format!("{place}.{theme}: {value:?} is not #RRGGBB"))?;
            line(values, &format!("{field}: Color(0x{digits:06X}),"));
        }
    }
    line(out, "/// Every colour of one theme.");
    line(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
    line(out, &format!("pub struct Palette {{\n{fields}}}"));
    line(
        out,
        &format!("pub static LIGHT: Palette = Palette {{\n{light}}};"),
    );
    line(
        out,
        &format!("pub static DARK: Palette = Palette {{\n{dark}}};"),
    );
    Ok(())
}

fn space(out: &mut String, steps: &Value) -> Result<(), String> {
    let steps = steps.as_array().ok_or("space is not a list")?;
    if steps.len() != SPACE.len() {
        return Err(format!(
            "space needs {} steps, it has {}",
            SPACE.len(),
            steps.len()
        ));
    }
    module(out, "space", |out| {
        for (name, value) in SPACE.iter().zip(steps) {
            let value = number(value, "space")?;
            line(
                out,
                &format!("pub const {name}: gpui_kit::Pixels = gpui_kit::px({value:?});"),
            );
        }
        Ok(())
    })
}

fn numbers(
    out: &mut String,
    name: &str,
    values: &Map<String, Value>,
    rust: impl Fn(f64) -> String,
) -> Result<(), String> {
    module(out, name, |out| {
        for (key, value) in values {
            let value = number(value, &format!("{name}.{key}"))?;
            line(
                out,
                &format!("pub const {}: {};", constant(key), rust(value)),
            );
        }
        Ok(())
    })
}

fn module(
    out: &mut String,
    name: &str,
    body: impl FnOnce(&mut String) -> Result<(), String>,
) -> Result<(), String> {
    line(out, &format!("pub mod {name} {{"));
    body(out)?;
    line(out, "}");
    Ok(())
}

/// The families of a CSS font stack, without quotes.
fn families(value: &Value, place: &str) -> Result<Vec<String>, String> {
    let families: Vec<String> = text(value, place)?
        .split(',')
        .map(|family| family.trim().trim_matches('"').to_owned())
        .collect();
    if families.iter().any(String::is_empty) {
        return Err(format!("type.{place} has an empty font family"));
    }
    Ok(families)
}

fn only(map: &Map<String, Value>, place: &str, known: &[&str]) -> Result<(), String> {
    match map.keys().find(|key| !known.contains(&key.as_str())) {
        Some(key) => Err(format!("{place} has {key:?}, which nothing reads")),
        None => Ok(()),
    }
}

fn get<'a>(map: &'a Map<String, Value>, key: &str) -> Result<&'a Value, String> {
    map.get(key).ok_or_else(|| format!("{key:?} is missing"))
}

fn section<'a>(map: &'a Map<String, Value>, key: &str) -> Result<&'a Map<String, Value>, String> {
    object(get(map, key)?, key)
}

fn object<'a>(value: &'a Value, place: &str) -> Result<&'a Map<String, Value>, String> {
    value
        .as_object()
        .filter(|map| !map.is_empty())
        .ok_or_else(|| format!("{place} is not an object with entries"))
}

fn text<'a>(value: &'a Value, place: &str) -> Result<&'a str, String> {
    value
        .as_str()
        .ok_or_else(|| format!("{place} has a value that is not text"))
}

fn number(value: &Value, place: &str) -> Result<f64, String> {
    value
        .as_f64()
        .filter(|number| *number > 0.0)
        .ok_or_else(|| format!("{place} has a value that is not a number above 0"))
}

fn constant(name: &str) -> String {
    name.replace('-', "_").to_uppercase()
}

fn line(out: &mut String, text: &str) {
    // Writing to a String cannot fail.
    let _ = writeln!(out, "{text}");
}
