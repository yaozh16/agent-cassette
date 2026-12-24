//! AgentENV deployment, service environment and native TOML overrides.
use crate::common::helpers::merge::merge;
use crate::workload::storage::Result;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

#[derive(Default, Deserialize, Serialize)]
pub(crate) struct Resources {
    pub cpu_quota_cores: Option<f64>,
    pub cpuset: Option<String>,
    pub memory_budget_gib: Option<f64>,
    pub swap_budget_gib: Option<f64>,
}

#[derive(Deserialize, Serialize)]
#[serde(default)]
pub(crate) struct Runtime {
    pub api_host: String,
    pub api_port: u16,
    pub guest_url: Option<String>,
    pub instance: String,
    pub server: Option<PathBuf>,
    pub server_config: Option<PathBuf>,
    pub home: Option<PathBuf>,
    pub key_path: Option<PathBuf>,
    pub runtime_user: Option<String>,
    pub network_namespace: Option<String>,
    pub startup_timeout_sec: u64,
    pub firecracker: Option<PathBuf>,
    pub ublk_daemon: Option<PathBuf>,
    pub config: Value,
    pub environment: BTreeMap<String, String>,
    pub cgroup: Option<PathBuf>,
}
impl Default for Runtime {
    fn default() -> Self {
        Self {
            api_host: "127.0.0.1".into(),
            api_port: 28651,
            guest_url: None,
            instance: "cassette".into(),
            server: None,
            server_config: None,
            home: None,
            key_path: None,
            runtime_user: None,
            network_namespace: None,
            startup_timeout_sec: 180,
            firecracker: None,
            ublk_daemon: None,
            config: json!({}),
            environment: BTreeMap::new(),
            cgroup: None,
        }
    }
}
impl Runtime {
    pub fn url(&self) -> String {
        format!("http://{}:{}", self.api_host, self.api_port)
    }
    pub fn key(&self) -> Option<PathBuf> {
        self.key_path
            .clone()
            .or_else(|| self.home.as_ref().map(|p| p.join("secrets/api-key")))
    }
    pub fn generate(&self, dir: &Path) -> Result<Value> {
        let raw = fs::read_to_string(self.server_config.as_ref().ok_or("missing server_config")?)?;
        let mut cfg = serde_json::to_value(raw.parse::<toml::Value>()?)?;
        for (path, value) in self.config.as_object().into_iter().flatten() {
            let mut field = &mut cfg;
            let mut parts = path.split('.').peekable();
            while let Some(part) = parts.next() {
                if parts.peek().is_none() {
                    if value.is_null() {
                        if let Some(table) = field.as_object_mut() {
                            table.remove(part);
                        }
                    } else {
                        merge(&mut field[part], value.clone());
                    }
                    break;
                }
                field = &mut field[part];
            }
        }
        cfg["runtime_path"] = json!(dir);
        if let Some(home) = &self.home {
            cfg["home_path"] = json!(home)
        }
        if let Some(binary) = &self.firecracker {
            cfg["firecracker"]["binary_path"] = json!(binary)
        }
        if let Some(binary) = &self.ublk_daemon {
            cfg["ublk"]["daemon_binary_path"] = json!(binary)
        }
        cfg["ublk"]["daemon_socket_path"] = json!(dir.join("ublk-daemon.sock"));
        fs::write(dir.join("server.toml"), toml::to_string(&cfg)?)?;
        Ok(cfg)
    }
}
