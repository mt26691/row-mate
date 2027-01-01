//! What `Workspace::apply` promises to everyone who sends commands. One binary, so that it links once.
#![cfg(test)]

mod any_order;
mod desk;
mod edits;
mod rules;
mod typing;
