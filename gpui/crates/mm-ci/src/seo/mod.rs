//! Weekly search report (`mm-ci seo-report`): pulls Bing Webmaster, Google Search Console,
//! Yandex Webmaster and GitHub release counters, compares against last week's state, and writes
//! `seo-report.md` and `seo-state.json`.

pub mod clients;
pub mod consoles;
pub mod fmt;
pub mod google;
pub mod report;
pub mod state;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_net;

pub use report::run;
