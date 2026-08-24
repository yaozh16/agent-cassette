use std::collections::HashMap;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use clap::{Parser, Subcommand};

use agent_cassette::common::config::Config;
use agent_cassette::common::helpers::error::{Error, Result};
use agent_cassette::common::operation_directory::{create_operation_directory, OperationDirectory};
use agent_cassette::common::telemetry::sink::TelemetrySink;
use agent_cassette::config::AppConfig;
use agent_cassette::control::account::vault::create_vault;
use agent_cassette::control::group::GroupControl;
use agent_cassette::control::runtime::policy::{
    DirectShapePolicy, FaultPolicy, ProxyPolicy, RuntimePolicy, ShapingPolicy,
};
use agent_cassette::control::{
    create_account_control, create_runtime_control, create_script_control, create_state_handle,
    ControlState, StateStore,
};
use agent_cassette::gateway::auth::create_auth;
use agent_cassette::gateway::router::{
    BackendContext, BackendStream, GroupEntry, GroupRouter, LlmBackend,
};
use agent_cassette::gateway::telemetry::EdgeTelemetry;
use agent_cassette::gateway::Gateway;
use agent_cassette::proxy::{create_proxy, Proxy};
use agent_cassette::recorder::create_recorder_in;
use agent_cassette::replay::create_replay_with_probe_in;
use agent_cassette::script_store::{create_store_in, ScriptStore, ScriptUpdateSink};
use agent_cassette::telemetry::start_telemetry_in;

#[derive(Parser)]
#[command(
    name = "agent-cassette",
    version,
    about = "Controllable MockLLM test base (unified LLM endpoint: forward / record / replay)",
    subcommand_precedence_over_arg = true
)]
struct Cli {
    /// TOML config file path (default: config.toml; generated from schema defaults if missing)
    #[arg(value_name = "CONFIG")]
    config: Option<PathBuf>,
    /// Run in background (daemon); foreground is the default
    #[arg(short, long)]
    daemon: bool,
    /// PID file for background mode (default: data/agent-cassette.pid)
    #[arg(long, global = true)]
    pid_file: Option<PathBuf>,
    /// Log file for background mode (default: data/agent-cassette.log)
    #[arg(long, global = true)]
    log_file: Option<PathBuf>,
    /// Internal entry for the background child process
    #[arg(long, hide = true)]
    daemon_child: bool,
    #[command(subcommand)]
    command: Option<Command>,
}

impl Cli {
    fn pid_file(&self) -> PathBuf {
        self.pid_file
            .clone()
            .unwrap_or_else(|| PathBuf::from("data/agent-cassette.pid"))
    }

    fn log_file(&self) -> PathBuf {
        self.log_file
            .clone()
            .unwrap_or_else(|| PathBuf::from("data/agent-cassette.log"))
    }
}

#[derive(Subcommand)]
enum Command {
    /// Regenerate config.example.toml and the configuration doc from schema
    GenConfig {
        /// Output path for the generated example config (default: config.example.toml)
        #[arg(value_name = "EXAMPLE")]
        example: Option<PathBuf>,
        /// Output path for the generated configuration doc (markdown)
        #[arg(value_name = "DOC")]
        doc: Option<PathBuf>,
    },
    /// Print the root config JSON Schema
    Schema,
    /// Stop the background (-d) instance
    Stop,
    /// Show whether the background (-d) instance is running
    Status,
}

#[tokio::main]
async fn main() -> ExitCode {
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Error: {error}");
            ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let cli = Cli::parse();
    match &cli.command {
        Some(Command::GenConfig { example, doc }) => {
            let example = example
                .clone()
                .unwrap_or_else(|| PathBuf::from("config.example.toml"));
            std::fs::write(&example, agent_cassette::config::render_default_toml(true))?;
            tracing::info!(path = %example.display(), "wrote generated config template");
            if let Some(doc) = doc.clone() {
                std::fs::write(doc, agent_cassette::config::render_config_docs_md())?;
                tracing::info!("wrote generated config doc");
            }
            return Ok(());
        }
        Some(Command::Schema) => {
            let schema: serde_json::Value = agent_cassette::config::AppConfig::schema().into();
            println!(
                "{}",
                serde_json::to_string_pretty(&schema).unwrap_or_default()
            );
            return Ok(());
        }
        _ => {}
    }
    let config_path = cli
        .config
        .clone()
        .unwrap_or_else(|| PathBuf::from("config.toml"));
    let config_path = if config_path.is_absolute() {
        config_path
    } else {
        std::env::current_dir()?.join(config_path)
    };
    let raw = match std::fs::read_to_string(&config_path) {
        Ok(raw) => raw,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let template = agent_cassette::config::render_default_toml(true);
            if let Err(we) = std::fs::write(&config_path, template) {
                return Err(Error::Invalid(format!(
                    "config file not found: {} (also failed to write a template: {we})",
                    config_path.display()
                )));
            }
            tracing::warn!(
                path = %config_path.display(),
                "config file not found; generated a template from schema defaults"
            );
            return Err(Error::Invalid(format!(
                "config file not found: {}. Generated a template from schema \
                 defaults at {} — fill the # required fields (CHANGE_ME) and restart.",
                config_path.display(),
                config_path.display()
            )));
        }
        Err(e) => {
            return Err(Error::Invalid(format!(
                "cannot read config file {}: {e}",
                config_path.display()
            )));
        }
    };
    let cfg = AppConfig::from_toml_str(&raw)?;
    let operation_directory = create_operation_directory(&cfg.operation_directory)?;
    let pid_file = operation_directory.resolve(cli.pid_file());
    let log_file = operation_directory.resolve(cli.log_file());

    match cli.command {
        Some(Command::Stop) => return agent_cassette::common::daemon::stop(&pid_file),
        Some(Command::Status) => {
            agent_cassette::common::daemon::status(&pid_file)?;
            return Ok(());
        }
        _ => {}
    }

    if cli.daemon {
        let child_args = vec![
            "--daemon-child".to_string(),
            "--pid-file".to_string(),
            pid_file.display().to_string(),
            "--log-file".to_string(),
            log_file.display().to_string(),
            config_path.display().to_string(),
        ];
        return agent_cassette::common::daemon::start(&child_args, &pid_file, &log_file);
    }

    let daemon_child = cli.daemon_child;
    let _instance_lock = if daemon_child {
        Some(agent_cassette::common::daemon::acquire_instance_lock(
            &pid_file,
        )?)
    } else {
        None
    };
    let readiness_pid_file = daemon_child.then(|| pid_file.clone());
    let result = run_server(
        &cfg,
        Arc::clone(&operation_directory),
        readiness_pid_file.as_deref(),
    )
    .await;
    if daemon_child {
        let _ = std::fs::remove_file(&pid_file);
        let _ = agent_cassette::common::daemon::clear_readiness(&pid_file);
    }
    result
}

async fn run_server(
    cfg: &AppConfig,
    operation_directory: Arc<OperationDirectory>,
    readiness_pid_file: Option<&std::path::Path>,
) -> Result<()> {
    // 打点导出器：所有容器共享同一传输
    let telemetry = start_telemetry_in(&cfg.telemetry, &operation_directory)?;
    let sink: Arc<dyn TelemetrySink> = telemetry.sink();

    // 剧本仓库
    let store = create_store_in(&cfg.script_store, &operation_directory)?;

    // 服务组剧本仓库注册表（组录制同步回全局的写入目标）
    let group_stores: Arc<RwLock<HashMap<String, Arc<dyn ScriptStore>>>> =
        Arc::new(RwLock::new(HashMap::new()));
    let sinks: Arc<RwLock<HashMap<String, Arc<dyn ScriptUpdateSink>>>> =
        Arc::new(RwLock::new(HashMap::new()));

    // 录制（proxy 录制模式的消费端）
    let recorder = create_recorder_in(
        &cfg.recorder,
        store.clone(),
        sink.clone(),
        group_stores.clone(),
        sinks.clone(),
        &operation_directory,
    )?;

    // 运行策略种子（控制面与数据面共享的初始值；运行期变更经 ControlState 持久化）
    let seed_policy = RuntimePolicy {
        mode: cfg.gateway.router.default_mode,
        seed: cfg.replay.seed,
        shaping: ShapingPolicy {
            mode: cfg.replay.shaping.mode.clone(),
            direct: DirectShapePolicy {
                ttft_ms: cfg.replay.shaping.direct.ttft_ms,
                tpot_ms: cfg.replay.shaping.direct.tpot_ms,
            },
        },
        fault: FaultPolicy {
            enabled: cfg.replay.fault.enabled,
            heavy_tail_ms: cfg.replay.fault.heavy_tail_ms,
            heavy_tail_prob: cfg.replay.fault.heavy_tail_prob,
            mid_stream_after: cfg.replay.fault.mid_stream_after,
            reset_after: cfg.replay.fault.reset_after,
            error_code: cfg.replay.fault.error_code.clone(),
        },
        proxy: ProxyPolicy {
            recording: cfg.proxy.forward.recording,
        },
        probe: cfg.replay.probe.clone(),
        matcher: None,
        model: None,
    };

    // 运行时状态：加载或首启种子（单文件 JSON 全量快照，见 docs/architecture/07）
    let state_file = cfg.control.state.resolve_state_file(&operation_directory);
    let state_store = StateStore::new(state_file.clone());
    let mut state = state_store.load()?;
    if state.is_empty() {
        state = ControlState::seed(
            seed_policy.clone(),
            cfg.service_groups.clone(),
            cfg.proxy.governance.clone(),
        );
        // 仅首启（无文件）写种子；损坏回落场景不覆盖（下次变更重建）。
        if !state_file.exists() {
            state_store.save(&state)?;
        }
    }
    let state_handle = create_state_handle(state_store, state.clone());

    // 运行策略（控制面与数据面共享）
    let policy_handle = Arc::new(RwLock::new(
        state.default_policy.clone().unwrap_or(seed_policy),
    ));

    // 真实转发
    let proxy = create_proxy(
        &cfg.proxy,
        Some(recorder.recording()),
        Some(recorder.recording_hook()),
        policy_handle.clone(),
        sink.clone(),
    )?;

    // 回放引擎（replay-proxy 探针同步回放）
    let probe_client = proxy.probe_client();
    let replay = create_replay_with_probe_in(
        &cfg.replay,
        store.clone(),
        policy_handle.clone(),
        sink.clone(),
        Some(probe_client.clone()),
        &operation_directory,
    )?;
    let default_sink: Arc<dyn ScriptUpdateSink> = replay.clone();
    sinks
        .write()
        .map_err(|_| {
            agent_cassette::common::helpers::error::Error::Internal("sinks lock poisoned".into())
        })?
        .insert("default".to_string(), default_sink);

    // 服务组两级路由：默认组 + 模式路径；混合后端按组策略实时构造
    let governance = proxy.governance();
    if let Some(g) = state.governance.clone() {
        governance.update(g)?;
    }
    let forward_backend: Arc<dyn LlmBackend> = Arc::new(ForwardBackend { proxy });
    let default_entry = Arc::new(GroupEntry {
        id: "default".to_string(),
        policy: policy_handle.clone(),
        replay,
        enabled_modes: RwLock::new(cfg.gateway.router.mode_enable.clone()),
        mixed: std::sync::OnceLock::new(),
    });
    let group_router = Arc::new(GroupRouter::new(default_entry, forward_backend));

    // 服务组管理面：按运行时状态快照创建初始组（state 为权威，config 仅首启种子）
    let group_control = Arc::new(GroupControl::with_probe_in(
        group_router.clone(),
        cfg.replay.clone(),
        sink.clone(),
        store.clone(),
        group_stores.clone(),
        sinks.clone(),
        Some(probe_client),
        Arc::clone(&operation_directory),
    ));
    for (id, gc) in &state.groups {
        group_control.create(Some(id.clone()), gc)?;
    }

    // 管理面
    let _runtime_control = create_runtime_control(&cfg.control.runtime, policy_handle.clone());
    let script_control = create_script_control(
        &cfg.control.script,
        store.clone(),
        group_stores.clone(),
        recorder.hook_plan_admin(),
    );
    let _account_control = create_account_control(&cfg.control.account, create_vault());

    // 接入网关
    let auth = create_auth(&cfg.gateway.auth);
    let edge_telemetry = Arc::new(EdgeTelemetry::new(sink));
    let gateway = Arc::new(Gateway::new_in(
        &cfg.gateway,
        group_router,
        group_control,
        auth,
        edge_telemetry,
        governance,
        telemetry.clone(),
        script_control,
        state_handle,
        &operation_directory,
    ));

    let server = gateway.bind().await?;
    let endpoint = server.endpoint().to_string();
    let _service_registration =
        agent_cassette::common::service_discovery::register_agent_endpoint(&endpoint)?;
    if let Some(pid_file) = readiness_pid_file {
        agent_cassette::common::daemon::publish_readiness(pid_file, &[endpoint.clone()])?;
    }
    server.serve().await
}

struct ForwardBackend {
    proxy: Arc<Proxy>,
}

#[async_trait]
impl LlmBackend for ForwardBackend {
    async fn stream(
        &self,
        ctx: BackendContext,
        _req: agent_cassette::common::contracts::protocol::LlmRequest,
        raw: serde_json::Value,
    ) -> Result<BackendStream> {
        let stream = self
            .proxy
            .router()
            .forward(
                &ctx.session_id,
                &ctx.request_id,
                &ctx.group,
                ctx.force_recording,
                raw,
            )
            .await?;
        Ok(BackendStream {
            events: stream.events,
        })
    }
}
