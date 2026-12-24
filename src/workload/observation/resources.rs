//! Sample the AgentENV slice independently from the Cassette process.
use super::super::{
    observation::Observation,
    storage::{append, save, Result},
};
use super::Progress;
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    fs,
    io::{Read, Seek, Write},
    path::{Path, PathBuf},
    time::Instant,
};

fn counters(path: &Path) -> BTreeMap<String, u64> {
    fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| {
            let (key, value) = l.split_once(' ')?;
            Some((key.to_owned(), value.trim().parse().ok()?))
        })
        .collect()
}
fn number(path: PathBuf) -> u64 {
    fs::read_to_string(path)
        .unwrap_or_default()
        .trim()
        .parse()
        .unwrap_or_default()
}

#[derive(Default)]
pub(crate) struct Monitor {
    group: PathBuf,
    legacy: bool,
    peak: u64,
    peak_file: Option<fs::File>,
    swap: u64,
    events: BTreeMap<String, u64>,
    first: Option<[u64; 3]>,
    last: Option<Instant>,
    summary_at: Option<Instant>,
    pub summary: Value,
}
impl Monitor {
    pub fn open(group: Option<PathBuf>) -> Self {
        let Some(group) = group else {
            return Self::default();
        };
        let legacy = group.join("memory.usage_in_bytes").exists();
        // v2 peak resets can be local to this descriptor. Keep it until the last sample.
        let peak_path = group.join(if legacy {
            "memory.max_usage_in_bytes"
        } else {
            "memory.peak"
        });
        let peak_file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(peak_path)
            .and_then(|mut file| {
                file.write_all(b"0")?;
                Ok(file)
            })
            .ok();
        let events = counters(&group.join(if legacy {
            "memory.oom_control"
        } else {
            "memory.events"
        }));
        Self {
            group,
            legacy,
            peak_file,
            events,
            ..Self::default()
        }
    }
    fn usage(&self) -> [u64; 3] {
        let mut io = [0, 0, 0];
        if self.legacy {
            let rel = self
                .group
                .strip_prefix("/sys/fs/cgroup/memory")
                .unwrap_or(&self.group);
            io[0] = number(
                Path::new("/sys/fs/cgroup/cpuacct")
                    .join(rel)
                    .join("cpuacct.usage"),
            ) / 1000;
            let dir = Path::new("/sys/fs/cgroup/blkio").join(rel);
            let data = fs::read_to_string(dir.join("blkio.throttle.io_service_bytes_recursive"))
                .or_else(|_| fs::read_to_string(dir.join("blkio.throttle.io_service_bytes")))
                .unwrap_or_default();
            for line in data.lines() {
                let mut parts = line.split_whitespace().skip(1);
                let index = match parts.next() {
                    Some("Read") => 1,
                    Some("Write") => 2,
                    _ => continue,
                };
                io[index] += parts
                    .next()
                    .and_then(|s| s.parse::<u64>().ok())
                    .unwrap_or_default()
            }
        } else {
            io[0] = *counters(&self.group.join("cpu.stat"))
                .get("usage_usec")
                .unwrap_or(&0);
            for item in fs::read_to_string(self.group.join("io.stat"))
                .unwrap_or_default()
                .split_whitespace()
            {
                for (i, key) in [(1, "rbytes="), (2, "wbytes=")] {
                    if let Some(n) = item.strip_prefix(key) {
                        io[i] += n.parse::<u64>().unwrap_or_default()
                    }
                }
            }
        }
        io
    }
    pub fn sample(&mut self, p: &Progress, t: &Observation, force: bool) -> Result<()> {
        let dir = p.dir.join("observation");
        let (ram, swap) = if self.legacy {
            let ram = number(self.group.join("memory.usage_in_bytes"));
            let swap = counters(&self.group.join("memory.stat"))
                .get("total_swap")
                .copied()
                .unwrap_or_default();
            (ram, swap)
        } else {
            (
                number(self.group.join("memory.current")),
                number(self.group.join("memory.swap.current")),
            )
        };
        self.peak = self.peak.max(ram);
        self.swap = self.swap.max(swap);
        if !force
            && self
                .last
                .is_some_and(|at| at.elapsed().as_secs_f64() < t.interval_sec)
        {
            return Ok(());
        }
        self.last = Some(Instant::now());
        if let Some(file) = &mut self.peak_file {
            file.rewind()?;
            let mut value = String::new();
            file.read_to_string(&mut value)?;
            self.peak = self.peak.max(value.trim().parse()?);
        }
        let method = match (self.legacy, self.peak_file.is_some()) {
            (true, true) => "reset-memory.max_usage_in_bytes",
            (false, true) => "reset-memory.peak",
            (true, false) => "sampled-memory.usage_in_bytes",
            (false, false) => "sampled-memory.current",
        };
        let mut events = counters(&self.group.join(if self.legacy {
            "memory.oom_control"
        } else {
            "memory.events"
        }));
        for (name, value) in &mut events {
            *value = value.saturating_sub(*self.events.get(name).unwrap_or(&0))
        }
        let values = self.usage();
        let initial = self.first.get_or_insert(values);
        let [cpu, read, write]: [u64; 3] =
            std::array::from_fn(|i| values[i].saturating_sub(initial[i]));
        self.summary = json!({"physical_peak_bytes":self.peak,"peak_method":method,"swap_peak_bytes":self.swap,
            "memory_events":events,"cpu_usec":cpu,"read_bytes":read,"write_bytes":write});
        let mut point = p.state.lock().unwrap().view();
        point["resources"] = self.summary.clone();
        point["physical_bytes"] = json!(ram);
        point["swap_bytes"] = json!(swap);
        append(&dir.join("metrics.jsonl"), &point)?;
        if force
            || self
                .summary_at
                .is_none_or(|at| at.elapsed().as_secs_f64() >= t.summary_interval_sec)
        {
            save(&dir.join("cgroup-summary.json"), &self.summary)?;
            self.summary_at = Some(Instant::now());
        }
        Ok(())
    }
}
