//! The pure part of the any-to-any permissions: the keys, states and reasons
//! with their packet parsing ([`model`]) and the one function every screen reads
//! ([`effective`]). The stores, per-peer settings and rows stay in
//! `device_links::permissions`, which re-exports both modules.
//!
//! May depend on: `core::packet`, `core::sync`, serde.

pub mod effective;
pub mod health;
pub mod model;
