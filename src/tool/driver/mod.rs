//! 真实沙箱负载发生器。
mod instance;
mod observe;
mod run;
mod schedule;
pub(crate) use run::{Runs, Spec, Status};
