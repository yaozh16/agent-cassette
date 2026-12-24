//! In-place trajectory and pool loading.
mod profile;
mod source;
pub(super) use profile::WorkloadProfile;
pub(super) use source::{Dataset, Trace, TraceStep};
mod catalog;
