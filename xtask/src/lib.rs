//! Repository automation, as a library so its rules can be tested.
//!
//! `cargo xtask <task>` is the single entry point an agent uses to verify its work. The checks
//! it performs decide whether a green tree means anything, so they are unit-tested against
//! fixtures rather than trusted to be right.

#![forbid(unsafe_code)]

pub mod affected;
pub mod architecture;
pub mod baseline;
pub mod binary_size;
pub mod bindings;
pub mod change;
pub mod conformance;
pub mod conformance_examples;
pub mod contracts;
pub mod evidence;
pub mod metrics;
pub mod narrative;
pub mod notices;
pub mod perf;
pub mod provenance;
pub mod reference;
pub mod reproducibility;
pub mod scan;
pub mod soak;
pub mod supply_chain;
pub mod temporal;
pub mod terminology;
pub mod verification;
