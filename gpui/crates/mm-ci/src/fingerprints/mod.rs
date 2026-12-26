//! Catalog fingerprint generator (`mm-ci gen-fingerprints`) and commit subject builder
//! (`mm-ci index-delta`), plus the shared line-broken JSON formatter (`json_lines`).

pub mod delta;
pub mod json_lines;
pub mod logic;
pub mod run;

#[cfg(test)]
mod tests;

pub use delta::run as run_index_delta;
pub use run::run as run_gen_fingerprints;
