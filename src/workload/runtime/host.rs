//! Hold the deployment lock and manage only resources acquired by this job.
use super::super::storage::{JobStore, Result};
use super::{Resources, Runtime};
use fs2::FileExt;
use serde_json::json;
use std::{
    fs::{self, File},
    net::TcpStream,
    path::{Path, PathBuf},
    process::Command,
    sync::Arc,
    time::{Duration, Instant},
};

pub(super) fn run(cmd: &mut Command) -> Result<String> {
    let out = cmd.output()?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).into_owned().into());
    }
    Ok(String::from_utf8(out.stdout)?.trim().into())
}
fn ctl(args: &[&str]) -> Result<String> {
    run(Command::new("systemctl").args(args))
}

fn cpus(resources: &Resources) -> Result<String> {
    if let Some(list) = &resources.cpuset {
        return Ok(list.clone());
    }
    let status = fs::read_to_string("/proc/self/status")?;
    let mask = status
        .lines()
        .find_map(|l| l.strip_prefix("Cpus_allowed_list:"))
        .ok_or("missing CPU affinity")?;
    let mut cpus = vec![];
    for span in mask.trim().split(',') {
        let (lo, hi) = span.split_once('-').unwrap_or((span, span));
        cpus.extend((lo.parse::<usize>()?..=hi.parse()?).map(|cpu| cpu.to_string()));
    }
    if let Some(quota) = resources.cpu_quota_cores {
        cpus.truncate(quota.ceil() as usize)
    }
    Ok(cpus.join(","))
}

pub(crate) struct Environment {
    _lock: Option<File>,
    pub cgroup: Option<PathBuf>,
    pub key: Option<PathBuf>,
    unit: Option<String>,
    directory: Option<PathBuf>,
    cpuset: Option<PathBuf>,
    store: Arc<JobStore>,
    id: u64,
}
impl Environment {
    pub fn acquire(rt: &Runtime, store: Arc<JobStore>, id: u64) -> Result<Self> {
        let instance = &rt.instance;
        // Use the same unit naming and advisory lock as template preparation.
        if !instance
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic())
            || !instance
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            return Err("invalid service instance".into());
        }
        let lock = if rt.server.is_some() {
            let file = File::create(format!("/run/lock/{instance}.lock"))?;
            file.try_lock_exclusive()?;
            Some(file)
        } else {
            None
        };
        Ok(Self {
            _lock: lock,
            cgroup: rt.cgroup.clone(),
            key: rt.key(),
            unit: None,
            directory: None,
            cpuset: None,
            store,
            id,
        })
    }
    fn persist(&self) -> Result<()> {
        self.store.save_runtime(
            self.id,
            json!({"unit":self.unit,"directory":self.directory,"cpuset":self.cpuset}),
        )
    }
    pub fn restore(rt: &Runtime, store: Arc<JobStore>, id: u64) -> Result<Self> {
        let mut env = Self::acquire(rt, store, id)?;
        if let Some(data) = env.store.runtime(id)? {
            env.unit = serde_json::from_value(data["unit"].clone())?;
            env.directory = serde_json::from_value(data["directory"].clone())?;
            env.cpuset = serde_json::from_value(data["cpuset"].clone())?;
        }
        Ok(env)
    }
    pub fn owns_service(&self) -> bool {
        self.unit.is_some()
    }
    pub fn start(&mut self, rt: &Runtime, r: &Resources) -> Result<()> {
        let Some(server) = &rt.server else {
            return Ok(());
        };
        let instance = &rt.instance;
        let unit = format!("{instance}-run.service");
        let slice = format!("{instance}.slice");
        let file = Path::new("/run/systemd/system").join(&slice);
        if file.exists()
            && !fs::read_to_string(&file)?
                .lines()
                .any(|line| line == "# Managed by Agent Cassette")
        {
            return Err(format!("unmanaged slice {slice}").into());
        }
        if ctl(&["is-active", "--quiet", &unit]).is_ok()
            || TcpStream::connect((rt.api_host.as_str(), rt.api_port)).is_ok()
        {
            return Err(format!("{unit} or its API port is occupied").into());
        }

        let cpus = cpus(r)?;
        let legacy = Path::new("/sys/fs/cgroup/memory/memory.limit_in_bytes").exists();
        let bytes = |gib: Option<f64>| {
            gib.map(|v| (((v * 1024.).round() as u64) << 20).to_string())
                .unwrap_or("infinity".into())
        };
        let memory = bytes(r.memory_budget_gib);
        let quota = r
            .cpu_quota_cores
            .map(|v| format!("{}%", v * 100.))
            .unwrap_or_default();
        let mut limits = vec!["CPUAccounting=yes".to_string(), format!("CPUQuota={quota}")];
        let root = if legacy {
            if r.swap_budget_gib.is_some() {
                return Err("separate swap limits require cgroup v2".into());
            }
            limits.push(format!("MemoryLimit={memory}"));
            "/sys/fs/cgroup/memory"
        } else {
            limits.extend([
                format!("MemoryMax={memory}"),
                format!("MemorySwapMax={}", bytes(r.swap_budget_gib)),
                format!("AllowedCPUs={cpus}"),
            ]);
            "/sys/fs/cgroup"
        };
        fs::write(
            file,
            format!(
                "{}\n[Slice]\nMemoryAccounting=yes\n{}\n",
                "# Managed by Agent Cassette",
                limits.join("\n")
            ),
        )?;
        ctl(&["daemon-reload"])?;
        ctl(&["start", &slice])?;
        run(Command::new("systemctl")
            .args(["set-property", "--runtime", &slice])
            .args(limits))?;
        let relative = ctl(&["show", "--value", "--property=ControlGroup", &slice])?;
        let group = Path::new(root).join(relative.trim_start_matches('/'));
        self.cgroup = Some(group.clone());
        let parent = Path::new("/run").join(instance);
        fs::create_dir_all(&parent)?;
        let dir = parent.join(format!("cassette-{}", self.id));
        fs::create_dir(&dir)?;
        self.directory = Some(dir.clone());
        self.persist()?;
        let cfg = rt.generate(&dir)?;
        let home = rt
            .home
            .clone()
            .or_else(|| cfg["home_path"].as_str().map(PathBuf::from));
        let config = dir.join("server.toml");
        let mut env = std::env::vars().collect::<std::collections::BTreeMap<_, _>>();
        env.extend(rt.environment.clone());
        for (key, value) in [("AENV_CONFIG_PATH", &config), ("AENV_RUNTIME_PATH", &dir)] {
            env.insert(key.into(), value.display().to_string());
        }
        if let Some(home) = home {
            self.key.get_or_insert(home.join("secrets/api-key"));
            env.insert("AENV_HOME_PATH".into(), home.display().to_string());
        }
        if let Some(daemon) = cfg["ublk"]["daemon_binary_path"].as_str() {
            env.insert("AENV_UBLK_DAEMON_BINARY_PATH".into(), daemon.into());
        }
        env.insert(
            "API_ADDR".into(),
            format!("{}:{}", rt.api_host, rt.api_port),
        );
        let mut cmd = Command::new("systemd-run");
        cmd.args(["--quiet", "--collect"])
            .arg(format!("--unit={unit}"))
            .arg(format!("--slice={slice}"));
        for prop in [
            "Delegate=yes",
            "MemoryAccounting=yes",
            "SupplementaryGroups=kvm",
            "LimitNOFILE=1048576",
            "LimitMEMLOCK=infinity",
            "KillMode=mixed",
            "TimeoutStopSec=45",
            "Restart=no",
            "InaccessiblePaths=-/sys/fs/cgroup/aenv",
        ] {
            cmd.args(["--property", prop]);
        }
        if let Some(user) = &rt.runtime_user {
            run(Command::new("chown").arg(format!("{user}:")).arg(&dir))?;
            cmd.arg(format!("--property=User={user}"));
            if run(Command::new("id").args(["-u", user]))? != "0" {
                for key in ["AmbientCapabilities", "CapabilityBoundingSet"] {
                    cmd.arg(format!(
                        "--property={key}=CAP_SYS_ADMIN CAP_NET_ADMIN CAP_SYS_NICE"
                    ));
                }
            }
        }
        if let Some(ns) = &rt.network_namespace {
            cmd.arg(format!("--property=NetworkNamespacePath=/run/netns/{ns}"));
        }
        for (key, value) in env {
            cmd.arg(format!("--setenv={key}={value}"));
        }
        if legacy {
            let root = Path::new("/sys/fs/cgroup/cpuset");
            let set = root.join(format!("aenv-{instance}"));
            fs::create_dir_all(&set)?;
            self.cpuset = Some(set.clone());
            fs::write(set.join("cpuset.mems"), fs::read(root.join("cpuset.mems"))?)?;
            fs::write(set.join("cpuset.cpus"), cpus)?;
            let procs = set.join("cgroup.procs");
            if let Some(user) = &rt.runtime_user {
                run(Command::new("chown").arg(user).arg(&procs))?;
            }
            cmd.args(["/bin/sh", "-ec", r#"echo 0 > "$0" && exec "$@""#])
                .arg(procs);
        }
        run(cmd.arg(server).arg("--config").arg(config))?;
        self.unit = Some(unit);
        self.persist()?;
        Ok(())
    }
    pub async fn ready(&self, rt: &Runtime) -> Result<()> {
        let Some(unit) = &self.unit else {
            return Ok(());
        };
        let deadline = Instant::now() + Duration::from_secs(rt.startup_timeout_sec);
        let client = reqwest::Client::new();
        while Instant::now() < deadline {
            if ctl(&["is-active", "--quiet", unit]).is_err() {
                return Err(format!("{unit} exited during startup").into());
            }
            if client
                .get(format!("{}/health", rt.url()))
                .timeout(Duration::from_secs(2))
                .send()
                .await
                .is_ok_and(|r| r.status() == 204)
                && self.key.as_ref().is_none_or(|p| p.is_file())
            {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        Err("AgentENV startup timed out".into())
    }
    pub fn stop(&mut self) -> Result<()> {
        if let Some(unit) = &self.unit {
            if let Err(e) = ctl(&["stop", unit]) {
                if !e.to_string().contains("not loaded") {
                    return Err(e);
                }
            }
            self.unit = None;
        }
        if let Some(set) = self.cpuset.take().filter(|p| p.exists()) {
            fs::remove_dir(set)?
        }
        if let Some(dir) = self.directory.take().filter(|p| p.exists()) {
            fs::remove_dir_all(dir)?
        }
        Ok(())
    }
}
