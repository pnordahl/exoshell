#![forbid(unsafe_code)]
#![deny(clippy::float_arithmetic)]
#![deny(clippy::float_cmp)]

//! Headless Phase 1 verification, determinism, and rollback sync harness (`WS7`).
//!
//! Provides:
//! - Zero-dependency `fighter.yaml` loader for `data/fighters/<slug>/fighter.yaml`
//! - Deterministic 10,000-frame Vex-09 vs Kiln-4 full-mechanic input scenario
//! - Tick-by-tick dual-run determinism verifier (`0 desyncs`)
//! - Forced 7-frame rollback & misprediction-recovery sync harness (`penance-netcode`)

pub mod fighter_loader;
pub mod harness;
pub mod scenario;
