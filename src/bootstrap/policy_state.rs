use std::sync::{Arc, RwLock};

use crate::common::helpers::error::Result;
use crate::common::operation_directory::OperationDirectory;
use crate::config::AppConfig;
use crate::control::runtime::policy::{
    DirectShapePolicy, FaultPolicy, ProxyPolicy, RuntimePolicy, ShapingPolicy,
};
use crate::control::state::{create_state_handle, ControlState, ControlStateHandle, StateStore};

pub(super) struct PolicyState {
    pub snapshot: ControlState,
    pub handle: Arc<ControlStateHandle>,
    pub policy: Arc<RwLock<RuntimePolicy>>,
}

impl PolicyState {
    pub fn load(config: &AppConfig, directory: &OperationDirectory) -> Result<Self> {
        let seed = seed_policy(config);
        let state_file = config.control.state.resolve_state_file(directory);
        let store = StateStore::new(state_file.clone());
        let mut snapshot = store.load()?;
        if snapshot.is_empty() {
            snapshot = ControlState::seed(
                seed.clone(),
                config.gateway.router.mode_enable.clone(),
                config.service_groups.clone(),
                config.proxy.governance.clone(),
            );
            if !state_file.exists() {
                store.save(&snapshot)?;
            }
        }
        let policy = Arc::new(RwLock::new(snapshot.default_policy.clone().unwrap_or(seed)));
        let handle = create_state_handle(store, snapshot.clone());
        Ok(Self {
            snapshot,
            handle,
            policy,
        })
    }
}

fn seed_policy(config: &AppConfig) -> RuntimePolicy {
    RuntimePolicy {
        mode: config.gateway.router.default_mode,
        seed: config.replay.seed,
        shaping: ShapingPolicy {
            mode: config.replay.shaping.mode.clone(),
            direct: DirectShapePolicy {
                ttft_ms: config.replay.shaping.direct.ttft_ms,
                tpot_ms: config.replay.shaping.direct.tpot_ms,
            },
        },
        fault: FaultPolicy {
            enabled: config.replay.fault.enabled,
            heavy_tail_ms: config.replay.fault.heavy_tail_ms,
            heavy_tail_prob: config.replay.fault.heavy_tail_prob,
            mid_stream_after: config.replay.fault.mid_stream_after,
            reset_after: config.replay.fault.reset_after,
            error_code: config.replay.fault.error_code.clone(),
        },
        proxy: ProxyPolicy {
            recording: config.proxy.forward.recording,
        },
        probe: config.replay.probe.clone(),
        fallback: config.replay.fallback.clone(),
        matcher_select: None,
        model: None,
    }
}
