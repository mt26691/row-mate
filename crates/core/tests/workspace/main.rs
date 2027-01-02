//! What `Workspace::apply` promises to everyone who sends commands. One binary, so that it links once.
#![cfg(test)]

mod agents;
mod any_order;
mod big_query;
mod checks;
mod desk;
mod edits;
mod groups;
mod instances;
mod masks;
mod real_columns;
mod rules;
mod senders;
mod snapshot;
mod sources;
mod stored;
mod tabs;
mod typing;
