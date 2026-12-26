//! Cloudflare R2 mirror tools: S3 SigV4 client, cache purge, catalog walk, `r2-sync` and
//! `r2-toolchain`.

pub mod catalog;
pub mod client;
pub mod plan;
pub mod purge;
pub mod sync;
pub mod toolchain;

#[cfg(test)]
mod tests;

use crate::Out;

pub fn run_sync(args: &[String], out: Out) -> Result<u8, String> {
    sync::run(args, out)
}

pub fn run_toolchain(args: &[String], out: Out) -> Result<u8, String> {
    toolchain::run(args, out)
}
