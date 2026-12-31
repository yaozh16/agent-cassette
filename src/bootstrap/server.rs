use std::path::Path;
use std::sync::Arc;

use crate::common::helpers::error::Result;
use crate::common::operation_directory::OperationDirectory;
use crate::common::telemetry::sink::TelemetrySink;
use crate::config::AppConfig;
use crate::control::account::vault::create_vault;
use crate::control::{
    create_account_control, create_runtime_control, create_script_control_with_updates,
};
use crate::gateway::auth::create_auth;
use crate::gateway::telemetry::EdgeTelemetry;
use crate::gateway::Gateway;
use crate::telemetry::start_telemetry_in;
use crate::vcr::VcrService;

use super::policy_state::PolicyState;
use super::recording::RecordingRuntime;
use super::routing::RoutingRuntime;

pub struct ServerBootstrap<'a> {
    config: &'a AppConfig,
    operation_directory: Arc<OperationDirectory>,
}

impl<'a> ServerBootstrap<'a> {
    pub fn new(config: &'a AppConfig, operation_directory: Arc<OperationDirectory>) -> Self {
        Self {
            config,
            operation_directory,
        }
    }

    pub async fn serve(self, readiness_pid_file: Option<&Path>) -> Result<()> {
        let telemetry = start_telemetry_in(&self.config.telemetry, &self.operation_directory)?;
        let telemetry_sink: Arc<dyn TelemetrySink> = telemetry.sink();
        let recording = RecordingRuntime::start(
            self.config,
            telemetry_sink.clone(),
            &self.operation_directory,
        )?;
        let policy_state = PolicyState::load(self.config, &self.operation_directory)?;
        let routing = RoutingRuntime::build(
            self.config,
            &recording,
            &policy_state,
            telemetry_sink.clone(),
            self.operation_directory.clone(),
        )
        .await?;

        let _runtime_control =
            create_runtime_control(&self.config.control.runtime, policy_state.policy.clone());
        let update_sink = recording
            .update_sinks
            .read()
            .map_err(|_| {
                crate::common::helpers::error::Error::Internal("update sinks lock poisoned".into())
            })?
            .get("default")
            .cloned();
        let script_control = create_script_control_with_updates(
            &self.config.control.script,
            recording.store.clone(),
            recording.group_stores.clone(),
            recording.recorder.hook_plan_admin(),
            Some(telemetry_sink.clone()),
            update_sink,
        );
        let account_control = create_account_control(
            &self.config.control.account,
            create_vault(),
            routing.upstreams.clone(),
        );
        // VCR：root 相对路径按运行目录解析（与 script_store.root 同约定）
        let mut vcr_config = self.config.vcr.clone();
        vcr_config.root = self
            .operation_directory
            .resolve(&vcr_config.root)
            .to_string_lossy()
            .to_string();
        let vcr = Arc::new(VcrService::new(
            vcr_config,
            Arc::new(EdgeTelemetry::new(telemetry_sink.clone())),
        )?);
        let auth = create_auth(&self.config.gateway.auth);
        let tools = crate::tool::routes(
            &self.config.tool,
            &self.operation_directory,
            auth.clone(),
            telemetry_sink.clone(),
        )?;
        let routes = match crate::workload::routes(
            telemetry_sink.clone(),
            self.operation_directory.resolve("workloads"),
        )
        .await
        {
            Ok(workloads) => tools.merge(workloads),
            Err(error) => {
                tracing::error!(%error, "workload service unavailable");
                tools
            }
        };
        let gateway = Arc::new(
            Gateway::new_in(
                &self.config.gateway,
                routing.router,
                routing.groups,
                auth,
                Arc::new(EdgeTelemetry::new(telemetry_sink)),
                routing.governance,
                telemetry.clone(),
                script_control,
                policy_state.handle,
                account_control,
                &self.operation_directory,
            )
            .with_actrail_capture(Arc::new(crate::recorder::actrail::ActrailWebClient::new(
                &self.config.recorder.actrail.capture,
            )))
            .with_mcp(crate::mcp::McpService::new(
                crate::mcp::McpStore::new(self.operation_directory.resolve(&self.config.mcp.root)),
                self.config.mcp.replay_timing.clone(),
            ))
            .with_replay_engine(routing.replay_engine)
            .with_extension_routes(routes)
            .with_vcr(vcr),
        );

        let server = gateway.bind().await?;
        let endpoint = server.endpoint().to_string();
        let _registration = crate::common::service_discovery::register_agent_endpoint(&endpoint)?;
        if let Some(pid_file) = readiness_pid_file {
            crate::common::daemon::publish_readiness(pid_file, &[endpoint])?;
        }
        server.serve().await
    }
}
