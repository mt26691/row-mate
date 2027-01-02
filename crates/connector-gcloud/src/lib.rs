//! Reads Google Cloud logs through the `gcloud` program.

#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "T2209 takes from it, and T2208 shows what is left"
    )
)]
mod budget;
#[cfg_attr(not(test), expect(dead_code, reason = "T2205 and T2209 read with it"))]
mod entries;
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "T2204 and T2208 ask what only the filter knows")
)]
mod language;

pub use language::LogLanguage;
