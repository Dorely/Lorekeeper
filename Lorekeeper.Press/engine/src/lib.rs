//! Offline typesetting and PDF output. Start with [job::parse] and [job::Job::render].
pub mod flow;
pub mod font;
pub mod image;
pub mod inspect;
pub mod model;
pub mod pdf;
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub mod job;
