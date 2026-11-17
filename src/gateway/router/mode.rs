use std::pin::Pin;
use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use futures::Stream;

use crate::common::contracts::protocol::{LlmRequest, SseEvent};
use crate::common::helpers::error::{Error, Result};
use crate::control::runtime::policy::{Mode, RuntimePolicy};

pub type BoxStream<T> = Pin<Box<dyn Stream<Item = T> + Send>>;

#[derive(Debug, Clone, Default)]
pub struct ShapeOverrides {
    pub ttft_ms: Option<u32>,
    pub tpot_ms: Option<u32>,
}

#[derive(Debug, Clone)]
pub struct BackendContext {
    pub session_id: String,
    pub request_id: String,
    pub shape: ShapeOverrides,
    /// 服务组 id（默认组为空字符串）。
    pub group: String,
    /// 路径模式为 record 时强制开启录制（不修改全局策略）。
    pub force_recording: bool,
    /// 路径模式为 replay-proxy 时强制开启探针（不修改全局策略）。
    pub force_probe: bool,
    /// t0：网关收到 Agent 请求时间（us），探针打点对齐用。
    pub received_us: u64,
    /// 回放锁带：URL 带 instance 路径段时启用按序游标匹配。
    pub replay_lock: Option<ReplayLock>,
    /// 客户端来源 IP：锁定回放游标键掺入它，并发容器（IP 天然唯一）
    /// 即使共用同一 instance 名也自动获得独立游标。
    pub client_ip: Option<std::net::IpAddr>,
}

/// 回放锁带：磁带 + agent 实例（游标 key）。
#[derive(Debug, Clone)]
pub struct ReplayLock {
    pub tape_id: String,
    pub instance_id: String,
}

pub struct BackendStream {
    pub events: BoxStream<Result<SseEvent>>,
}

/// 数据面后端端口（proxy 转发 / replay 回放实现，消费者为 gateway）。
#[async_trait]
pub trait LlmBackend: Send + Sync {
    async fn stream(
        &self,
        ctx: BackendContext,
        req: LlmRequest,
        raw: serde_json::Value,
    ) -> Result<BackendStream>;
}

pub struct ModeRouter {
    forward: Arc<dyn LlmBackend>,
    mixed: Arc<dyn LlmBackend>,
    replay: Arc<dyn LlmBackend>,
    policy: Arc<RwLock<RuntimePolicy>>,
}

impl ModeRouter {
    pub fn new(
        forward: Arc<dyn LlmBackend>,
        mixed: Arc<dyn LlmBackend>,
        replay: Arc<dyn LlmBackend>,
        policy: Arc<RwLock<RuntimePolicy>>,
    ) -> Self {
        Self {
            forward,
            mixed,
            replay,
            policy,
        }
    }

    pub fn policy_handle(&self) -> Arc<RwLock<RuntimePolicy>> {
        Arc::clone(&self.policy)
    }

    pub fn mode(&self) -> Mode {
        self.policy.read().map(|p| p.mode).unwrap_or(Mode::Replay)
    }

    pub fn policy_snapshot(&self) -> RuntimePolicy {
        self.policy.read().map(|p| p.clone()).unwrap_or_default()
    }

    pub fn set_policy(&self, policy: RuntimePolicy) -> Result<()> {
        let mut guard = self.policy.write().map_err(lock_err)?;
        *guard = policy;
        Ok(())
    }

    pub async fn route(
        &self,
        ctx: BackendContext,
        req: LlmRequest,
        raw: serde_json::Value,
    ) -> Result<BackendStream> {
        match self.mode() {
            Mode::Forward => self.forward.stream(ctx, req, raw).await,
            Mode::Replay | Mode::ReplayProxy => self.replay.stream(ctx, req, raw).await,
            Mode::Mixed => self.mixed.stream(ctx, req, raw).await,
        }
    }
}

fn lock_err<E>(_e: E) -> Error {
    Error::Internal("policy lock poisoned".into())
}
