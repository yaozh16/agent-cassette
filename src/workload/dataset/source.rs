//! Read a dataset manifest and keep commands in memory only.
use super::super::storage::Result;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

#[derive(Deserialize, Serialize, Clone)]
pub(crate) struct Dataset {
    #[serde(default)]
    pub name: String,
    pub path: PathBuf,
    pub trajectory_dir: PathBuf,
    #[serde(default)]
    pub sandbox_template_map: BTreeMap<String, String>,
}

#[derive(Serialize)]
pub(crate) struct Trace {
    pub name: String,
    pub trace: String,
    pub language: String,
    pub commands: usize,
    pub delay_sec: f64,
    pub exec_sec: f64,
    pub sandbox_template: Option<String>,
    #[serde(skip)]
    steps: Vec<TraceStep>,
}

impl super::super::prewarm::TraceSource for Trace {
    type Step = TraceStep;

    fn take_steps(&mut self) -> Vec<Self::Step> {
        std::mem::take(&mut self.steps)
    }
}

pub(crate) struct TraceStep {
    pub action: String,
    pub delay_sec: f64,
}
#[derive(Deserialize)]
struct TraceDocument {
    #[serde(deserialize_with = "read_trajectory")]
    trajectory: Vec<TraceStep>,
}

fn read_trajectory<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Vec<TraceStep>, D::Error> {
    use serde::de::{IgnoredAny, SeqAccess, Visitor};
    struct Actions;

    impl<'de> Visitor<'de> for Actions {
        type Value = Vec<TraceStep>;

        fn expecting(&self, fmt: &mut std::fmt::Formatter) -> std::fmt::Result {
            fmt.write_str("trajectory array")
        }

        fn visit_seq<A: SeqAccess<'de>>(
            self,
            mut rows: A,
        ) -> std::result::Result<Self::Value, A::Error> {
            let mut steps = Vec::new();
            while let Some(row) = rows.next_element::<Value>()? {
                let Some(action) = row["action"]
                    .as_str()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                else {
                    continue;
                };
                if matches!(
                    action.to_ascii_lowercase().as_str(),
                    "submit" | "done" | "finish"
                ) {
                    while rows.next_element::<IgnoredAny>()?.is_some() {}
                    break;
                }
                steps.push(TraceStep {
                    action: action.into(),
                    delay_sec: row["delay_time"].as_f64().unwrap_or_default().max(0.),
                });
            }
            Ok(steps)
        }
    }

    deserializer.deserialize_seq(Actions)
}

impl TraceStep {
    fn load(path: &Path) -> Result<Vec<Self>> {
        let reader = std::io::BufReader::new(fs::File::open(path)?);
        Ok(serde_json::from_reader::<_, TraceDocument>(reader)?.trajectory)
    }
}

impl Dataset {
    pub fn load(&self, selected: Option<&super::profile::WorkloadProfile>) -> Result<Vec<Trace>> {
        let manifest = fs::read_to_string(self.path.join("manifest.csv"))?;
        let mut lines = manifest.lines();
        let headers: Vec<_> = lines
            .next()
            .ok_or("missing manifest header")?
            .split(',')
            .collect();
        let estimate = if cfg!(target_arch = "aarch64") {
            "exec_sec_arm"
        } else {
            "exec_sec_x86"
        };
        let mut result = Vec::new();
        // The verified manifest contains unquoted, single-line fields.
        for line in lines {
            let fields: BTreeMap<_, _> = headers.iter().copied().zip(line.split(',')).collect();
            let file = *fields.get("replay_file").ok_or("missing replay_file")?;
            if selected.is_some_and(|p| !p.entries.iter().any(|e| e.trace == file)) {
                continue;
            }
            let steps = TraceStep::load(&self.trajectory_dir.join(file))?;
            let name = *fields.get("instance_id").ok_or("missing instance_id")?;
            result.push(Trace {
                name: name.into(),
                trace: file.into(),
                language: fields.get("language").unwrap_or(&"").to_string(),
                sandbox_template: self
                    .sandbox_template_map
                    .get(file)
                    .or_else(|| self.sandbox_template_map.get(name))
                    .cloned(),
                exec_sec: fields
                    .get(estimate)
                    .and_then(|s| s.parse().ok())
                    .unwrap_or_default(),
                commands: steps.len(),
                delay_sec: steps.iter().map(|s| s.delay_sec).sum(),
                steps,
            });
        }
        Ok(result)
    }

    pub fn inspect(&self) -> Result<Value> {
        let traces = self.load(None)?;
        let mut languages = BTreeMap::new();
        for t in &traces {
            *languages.entry(&t.language).or_insert(0) += 1;
        }
        Ok(
            json!({"name":self.name,"path":self.path.canonicalize()?,"trajectory_dir":self.trajectory_dir,"sandbox_template_map":self.sandbox_template_map,
            "trace_count":traces.len(),"languages":languages,"mapped":traces.iter().filter(|t|t.sandbox_template.is_some()).count(),
            "commands":traces.iter().map(|t|t.commands).sum::<usize>(),
            "delay_sec":traces.iter().map(|t|t.delay_sec).sum::<f64>(),"traces":traces}),
        )
    }
}
