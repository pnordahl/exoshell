#![forbid(unsafe_code)]
#![deny(clippy::float_arithmetic)]
#![deny(clippy::float_cmp)]

//! Headless Phase 1 & Phase 2 verification, determinism, AI, and fuzzing harness (`WS7`).
//!
//! Provides:
//! - Zero-dependency `fighter.yaml` loader for `data/fighters/<slug>/fighter.yaml`
//! - Deterministic 10,000-frame full-mechanic input scenario
//! - Tick-by-tick dual-run determinism verifier (`0 desyncs`)
//! - Forced 7-frame rollback & misprediction-recovery sync harness (`exoshell-netcode`)
//! - Tiered deterministic CPU behavior trees (`Rookie` through `Grandmaster`)
//! - Deterministic infinite-combo and frame-trap fuzz assertion suites

pub mod ai;
pub mod fighter_loader;
pub mod fuzz;
pub mod harness;
pub mod scenario;
