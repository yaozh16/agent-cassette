use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

use agent_cassette::bootstrap::ServerBootstrap;
use agent_cassette::common::config::Config;
use agent_cassette::common::helpers::error::{Error, Result};
use agent_cassette::common::operation_directory::create_operation_directory;
use agent_cassette::config::AppConfig;

#[derive(Parser)]
#[command(
    name = "agent-cassette",
    version,
    about = "Agent Cassette: record, forward and replay LLM calls",
    subcommand_precedence_over_arg = true
)]
struct Cli {
    /// TOML config file path (default: config.toml)
    #[arg(short, long, global = true, value_name = "CONFIG")]
    config: Option<PathBuf>,
    /// Run in background (daemon); foreground is the default
    #[arg(short, long, global = true)]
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
    /// Serve only E2B tool sessions and runs (foreground)
    Tool,
    /// Start the service
    Start,
    /// Generate or refresh a TOML config and optionally write the Markdown reference
    GenConfig {
        /// Regenerate field comments while keeping configured values
        #[arg(long)]
        overwrite_comments: bool,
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
    /// Run as an MCP stdio shim (record wraps the real server; replay serves from tape)
    Mcp {
        /// Shim mode: record | replay
        #[arg(long)]
        mode: String,
        /// Tape / session id
        #[arg(long)]
        session: String,
        /// Gateway base URL, e.g. http://127.0.0.1:28652
        #[arg(long)]
        api: String,
        /// Real MCP server command after -- (record mode only)
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        server_cmd: Vec<String>,
    },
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
        Some(Command::GenConfig {
            example,
            doc,
            overwrite_comments,
        }) => {
            let example = example
                .clone()
                .unwrap_or_else(|| PathBuf::from("config.example.toml"));
            AppConfig::refresh_file(&example, *overwrite_comments)?;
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
        // MCP shim 不依赖网关配置文件（api/session/mode 全部来自参数）。
        Some(Command::Mcp {
            mode,
            session,
            api,
            server_cmd,
        }) => {
            return match mode.as_str() {
                "record" => {
                    agent_cassette::mcp::run_record_shim(
                        session.clone(),
                        api.clone(),
                        server_cmd.clone(),
                    )
                    .await
                }
                "replay" => {
                    agent_cassette::mcp::run_replay_shim(session.clone(), api.clone()).await
                }
                other => Err(Error::Invalid(format!(
                    "unknown mcp mode {other:?} (expected record|replay)"
                ))),
            };
        }
        _ => {}
    }

    // 显式 pid-file 是完整的生命周期定位信息；stop/status 不应被业务配置
    // 缺失、过期或损坏阻断。未显式指定时仍需读取 operation_directory，
    // 以解析实例默认的 data/agent-cassette.pid。
    if let Some(pid_file) = cli.pid_file.as_deref() {
        match &cli.command {
            Some(Command::Stop) => return agent_cassette::common::daemon::stop(pid_file),
            Some(Command::Status) => {
                agent_cassette::common::daemon::status(pid_file)?;
                return Ok(());
            }
            _ => {}
        }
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
            return Err(Error::Invalid(format!(
                "config file not found: {}. Generate one explicitly with: \
                 agent-cassette gen-config {}",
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
    if matches!(cli.command, Some(Command::Tool)) {
        return agent_cassette::bootstrap::serve_tools(&raw).await;
    }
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
            "--config".to_string(),
            config_path.display().to_string(),
            "--pid-file".to_string(),
            pid_file.display().to_string(),
            "--log-file".to_string(),
            log_file.display().to_string(),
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
    let result = ServerBootstrap::new(&cfg, operation_directory)
        .serve(readiness_pid_file.as_deref())
        .await;
    if daemon_child {
        let _ = std::fs::remove_file(&pid_file);
        let _ = agent_cassette::common::daemon::clear_readiness(&pid_file);
    }
    result
}
