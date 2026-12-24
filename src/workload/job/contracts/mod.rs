//! Typed task templates and effective job parameters.
mod config;
pub(crate) use config::{Job, JobTemplate};
mod request;
pub(crate) use request::{JobRequest, Preview};
