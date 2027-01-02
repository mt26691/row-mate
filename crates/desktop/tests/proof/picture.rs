//! Pictures of the display. ImageMagick takes and reads them.

use crate::app::run;
use serde_json::Value;
use std::{fs, path::Path};

#[derive(Clone, PartialEq)]
pub struct Picture {
    pub width: usize,
    pub height: usize,
    /// Red, green and blue of each pixel, row by row.
    pixels: Vec<u8>,
}

impl Picture {
    pub fn of_window(window: &str) -> Self {
        let taken = run(
            "import",
            &["-silent", "-window", window, "-depth", "8", "ppm:-"],
        )
        .stdout;
        // "P6", width, height and 255, each followed by one blank, then the pixels.
        let mut parts = taken.splitn(4, |byte| byte.is_ascii_whitespace());
        assert_eq!(parts.next(), Some(&b"P6"[..]));
        let mut number = || -> usize {
            std::str::from_utf8(parts.next().unwrap())
                .unwrap()
                .parse()
                .unwrap()
        };
        let (width, height) = (number(), number());
        let rest = parts.next().unwrap();
        let pixels = rest[rest.len() - width * height * 3..].to_vec();
        Self {
            width,
            height,
            pixels,
        }
    }

    pub fn save(&self, path: &Path) {
        let raw = path.with_extension("ppm");
        let mut ppm = format!("P6\n{} {}\n255\n", self.width, self.height).into_bytes();
        ppm.extend(&self.pixels);
        fs::write(&raw, ppm).unwrap();
        run("convert", &[raw.to_str().unwrap(), path.to_str().unwrap()]);
        fs::remove_file(raw).unwrap();
    }

    /// The colour in logical pixels from the top left, as `tokens.json` writes it.
    pub fn at(&self, x: usize, y: usize) -> String {
        assert!(
            x < self.width && y < self.height,
            "{x}, {y} is outside the picture"
        );
        let start = (y * self.width + x) * 3;
        let [red, green, blue] = self.pixels[start..start + 3] else {
            unreachable!("a pixel has three parts")
        };
        format!("#{red:02X}{green:02X}{blue:02X}")
    }

    /// Whether the title bar is, which nothing ever covers.
    pub fn is_dark(&self) -> bool {
        let start = (20 * self.width + self.width / 2) * 3;
        self.pixels[start] < 128
    }

    /// Whether the colour appears anywhere in this part. For text, whose edges are blended.
    pub fn has(&self, color: &str, bounds: &Value) -> bool {
        let part = |name: &str| bounds[name].as_f64().unwrap() as usize;
        let (left, top) = (part("x"), part("y"));
        let (right, bottom) = (left + part("width"), top + part("height"));
        (top..bottom).any(|y| (left..right).any(|x| self.at(x, y) == color))
    }
}
