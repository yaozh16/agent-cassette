use std::sync::{Arc, RwLock};

use crate::common::helpers::error::Result;
use crate::common::telemetry::sink::TelemetrySink;
use crate::control::runtime::policy::RuntimePolicy;
use crate::recorder::{RecordingHook, SessionRecording};
use crate::replay::probe::ProbeClient;
use crate::upstream::UpstreamService;

use super::forward::ForwardRouter;
use super::{governance, telemetry, Governance, ProxyConfig};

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

    pub fn probe_client(&self) -> Arc<dyn ProbeClient> {
        let client: Arc<dyn ProbeClient> = self.router.clone();
        client
    }
}

pub fn create_proxy(
    config: &ProxyConfig,
    upstreams: Arc<dyn UpstreamService>,
    recorder: Option<Arc<dyn SessionRecording>>,
    recording_hook: Option<Arc<dyn RecordingHook>>,
    policy: Arc<RwLock<RuntimePolicy>>,
    sink: Arc<dyn TelemetrySink>,
) -> Result<Arc<Proxy>> {
    let governance = governance::create_governance(&config.governance);
    let telemetry = telemetry::ProxyTelemetry::new(sink);
    let router = Arc::new(ForwardRouter::new(
        &config.forward,
        upstreams,
        governance,
        recorder,
        recording_hook,
        policy,
        telemetry,
    )?);
    Ok(Arc::new(Proxy { router }))
}
