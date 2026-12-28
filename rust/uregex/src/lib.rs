#![doc = include_str!("../README.md")]
#![no_std]
#![warn(missing_docs)]

extern crate alloc;

// The engine is a module of the core, so that the core can be published without a second crate.
#[path = "../../core/src/uregex/mod.rs"]
mod engine;

pub use engine::*;
