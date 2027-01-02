//! Decides what an actor may do with a statement, and hides masked values.
//!
//! [`Gate`] judges statements. [`for_agent`] is the only way from a value to an [`AgentValue`], and nothing else leaves for
//! an agent. Who may ask at all, and when, is decided in front of it, by `runtime`.

mod gate;
mod value;

pub use gate::Gate;
pub use value::{AgentValue, for_agent};
