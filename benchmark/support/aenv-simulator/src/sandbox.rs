//! Share sandbox state across HTTP connections and Tokio workers.
use crate::config::Config;
use bytes::Bytes;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::RwLock;

struct Sandbox {
    running: Bytes,
    paused: AtomicBool,
}

#[derive(Default)]
pub(crate) struct Sandboxes {
    next: AtomicU64,
    live: RwLock<BTreeMap<String, Sandbox>>,
}

pub(crate) fn templates(config: &Config) -> Bytes {
    let rows = json!([{
        "templateID": config.template,
        "buildStatus": "ready",
        "cpuCount": config.cpus,
        "memoryMB": config.memory_mib,
    }]);
    Bytes::from(rows.to_string())
}

impl Sandboxes {
    pub fn create(&self, request: Value) -> Bytes {
        let id = (self.next.fetch_add(1, Ordering::Relaxed) + 1).to_string();
        let response = json!({
            "sandboxID": id,
            "templateID": request["templateID"],
            "metadata": request["metadata"],
            "state": "running",
        });
        // Create and Connect return the same immutable fields and running state.
        let running = Bytes::from(response.to_string());
        let sandbox = Sandbox {
            running: running.clone(),
            paused: AtomicBool::new(false),
        };
        self.live.write().unwrap().insert(id, sandbox);
        running
    }

    pub fn pause(&self, id: &str) -> Option<()> {
        let live = self.live.read().unwrap();
        live.get(id)?.paused.store(true, Ordering::Relaxed);
        Some(())
    }

    pub fn resume(&self, id: &str) -> Option<Bytes> {
        let live = self.live.read().unwrap();
        let sandbox = live.get(id)?;
        sandbox.paused.store(false, Ordering::Relaxed);
        Some(sandbox.running.clone())
    }

    pub fn delete(&self, id: &str) {
        self.live.write().unwrap().remove(id);
    }

    pub fn list(&self) -> Bytes {
        let live = self.live.read().unwrap();
        let rows: Vec<Value> = live
            .values()
            .map(|sandbox| {
                let mut item: Value = serde_json::from_slice(&sandbox.running).unwrap();
                if sandbox.paused.load(Ordering::Relaxed) {
                    item["state"] = "paused".into();
                }
                item
            })
            .collect();
        Bytes::from(serde_json::to_vec(&rows).unwrap())
    }
}
