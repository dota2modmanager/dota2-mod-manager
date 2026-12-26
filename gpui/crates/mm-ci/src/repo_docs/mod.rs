//! Generated blocks in the repository's documents: dependency sentences in README.md and
//! README.ru.md (`doc-facts`), and the incident index table in docs/incidents/README.md
//! (`incidents`).

pub mod doc_facts;
pub mod incidents;

#[cfg(test)]
mod tests;

use crate::Out;

pub fn run_doc_facts(args: &[String], out: Out) -> Result<u8, String> {
    doc_facts::run(args, out)
}

pub fn run_incidents(args: &[String], out: Out) -> Result<u8, String> {
    incidents::run(args, out)
}
