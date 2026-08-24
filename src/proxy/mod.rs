//! 真实转发服务。

use std::sync::{Arc, RwLock};

use crate::common::helpers::error::Result;
use crate::common::telemetry::sink::TelemetrySink;
use crate::control::runtime::policy::RuntimePolicy;
use crate::recorder::{RecordingHook, SessionRecording};
use crate::replay::probe::ProbeClient;

pub mod account;
pub mod config;
pub mod forward;
pub mod governance;
pub mod provider;
pub mod telemetry;
pub mod trajectory;

use forward::ForwardRouter;

pub use account::AccountManager;
pub use config::ProxyConfig;
pub use forward::ForwardStream;
pub use governance::Governance;
pub use provider::{ProviderAdapter, ProviderRegistry, ProviderStream};
pub use trajectory::TrajectoryObserver;

pub struct Proxy {
    router: Arc<ForwardRouter>,
}

impl Proxy {
    pub fn router(&self) -> &Arc<ForwardRouter> {
        &self.router
    }

    pub fn governance(&self) -> Arc<dyn Governance> {
        Arc::clone(&self.router.governance())
    }

    /// 探针回调端口：复用转发容器的 Provider/账号，透明转发并计时。
    pub fn probe_client(&self) -> Arc<dyn ProbeClient> {
        let client: Arc<dyn ProbeClient> = self.router.clone();
        client
    }
}

pub fn create_proxy(
    cfg: &ProxyConfig,
    recorder: Option<Arc<dyn SessionRecording>>,
    recording_hook: Option<Arc<dyn RecordingHook>>,
    policy: Arc<RwLock<RuntimePolicy>>,
    sink: Arc<dyn TelemetrySink>,
) -> Result<Arc<Proxy>> {
    let account = account::create_account_manager(&cfg.account, &cfg.provider)?;
    let registry = Arc::new(provider::ProviderRegistry::new(&cfg.provider)?);
    let governance = governance::create_governance(&cfg.governance);
    let telemetry = telemetry::ProxyTelemetry::new(sink);
    let router = Arc::new(forward::ForwardRouter::new(
        &cfg.forward,
        registry,
        account,
        governance,
        recorder,
        recording_hook,
        policy,
        telemetry,
    )?);
    Ok(Arc::new(Proxy { router }))
}
