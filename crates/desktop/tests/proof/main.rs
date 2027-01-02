//! The real app on a display of its own, used as a person would use it, and photographed.
//!
//! `scripts/prove.sh S0` prepares the display and runs the tests of `s0.rs`, and with every slice those of `life.rs`
//! and `release.rs`. Every test is marked `ignore`, so that a plain `cargo test` compiles them and says that they did
//! not run.

#![cfg(test)]

mod app;
mod life;
mod picture;
mod release;
mod s0;
mod s1;
mod s2;
mod s3;
mod typing;
