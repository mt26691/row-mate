//! Decides what an actor may do with a statement, and hides masked values.
//!
//! [`Gate`] judges statements. Only an [`AgentValue`] leaves for an agent. [`for_agent`] makes one from a value of a result,
//! and [`text_for_agent`] from any other text. Who may ask at all, and when, is decided in front of it, by `runtime`.

mod contents;
mod gate;
mod value;

pub use gate::Gate;
pub use value::{AgentValue, for_agent, text_for_agent};
