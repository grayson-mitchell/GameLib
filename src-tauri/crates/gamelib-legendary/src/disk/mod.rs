//! Readers over legendary's own on-disk state. Each module here is a pure function over a path of
//! [`crate::ctx::LegendaryPaths`]; nothing here writes.

pub mod user;
