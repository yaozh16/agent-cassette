use super::{super::trace::Call, run::Spec};
use crate::common::helpers::error::{Error, Result};
use std::{cmp::Reverse, collections::BinaryHeap, sync::Arc};

pub(super) struct Capacity {
    pub calls: usize,
    pub instances: usize,
}

impl Capacity {
    pub fn for_run(spec: &Spec, calls: &[Arc<Call>]) -> Result<Self> {
        // Some process streams stay open until a later SendInput or CloseStdin arrives.
        // Reserve enough slots to deliver those requests for each admitted instance.
        let mut ends = BinaryHeap::new();
        let mut width = 1;
        for call in calls {
            while ends
                .peek()
                .is_some_and(|&Reverse(end)| end <= call.start_us)
            {
                ends.pop();
            }
            let path = call.request.path.split('?').next().unwrap_or_default();
            if path.starts_with("/process.Process/") || path.starts_with("/legacyprocess.Process/")
            {
                width = width.max(ends.len() + 1);
                if path.ends_with("/Start") || path.ends_with("/Connect") {
                    ends.push(Reverse(call.start_us.saturating_add(call.end_us)));
                }
            }
        }
        let instances = spec.instances as usize;
        let cap = spec
            .concurrency
            .map(|n| n as usize)
            .unwrap_or_else(|| (instances * width).min(1024));
        if !(1..=1024).contains(&cap) || cap < width {
            return Err(Error::Invalid(format!(
                "concurrency must be {width}..1024 for this trace"
            )));
        }
        Ok(Self {
            calls: cap,
            instances: (cap / width).min(instances),
        })
    }
}
