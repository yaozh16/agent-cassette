use std::sync::{Arc, OnceLock};

use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;

use crate::common::config::Config;
use crate::common::contracts::hook::HookPlanDraft;
use crate::common::contracts::profile::ToolSidecar;
use crate::common::contracts::script::Script;
use crate::common::helpers::error::Error;
use crate::common::helpers::time::{Clock, SystemClock};
use crate::config::AppConfig;
use crate::control::group::CreateGroupRequest;
use crate::control::runtime::policy::RuntimePolicy;
use crate::profile::build_profile;
use crate::proxy::governance::GovernanceConfig;
use crate::recorder::actrail::capture_sidecar;
use crate::replay::calibrate::{run_timing_calibration, CalibrationConfig};
use crate::script_store::ScriptHealthStatus;
use crate::upstream::UpstreamInput;

use super::super::Gateway;
use super::actrail::ActrailPreference;

/// 配置 root schema（AppConfig::schema()）：web 按 `#/$defs/<Type>` 取子 schema 动态渲染。
pub async fn get_schema() -> Response {
    static SCHEMA: OnceLock<serde_json::Value> = OnceLock::new();
    let schema = SCHEMA.get_or_init(|| serde_json::Value::from(AppConfig::schema()));
    Json(schema).into_response()
}

/// 默认组策略快照（兼容旧 /internal/policy）。
pub async fn get_policy(State(gw): State<Arc<Gateway>>) -> Response {
    let entry = gw.router().default_entry();
    let snapshot = entry.policy.read().map(|p| p.clone());
    match snapshot {
        Ok(p) => Json(p.clone()).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

/// 释放锁带回放会话：编排方在以同名 instance 发起新 run 前调用（幂等）。
/// 200 + released=false 表示本就无该会话；引擎未装配时 501。
pub async fn delete_replay_session(
    State(gw): State<Arc<Gateway>>,
    Path((tape_id, instance_id)): Path<(String, String)>,
) -> Response {
    for id in [&tape_id, &instance_id] {
        if let Err(error) = crate::common::helpers::validate_id(id) {
            return (StatusCode::BAD_REQUEST, error.to_string()).into_response();
        }
    }
    let Some(engine) = gw.replay_engine() else {
        return (
            StatusCode::NOT_IMPLEMENTED,
            "replay engine not assembled on this gateway",
        )
            .into_response();
    };
    let released = engine.release_session(&tape_id, &instance_id);
    Json(serde_json::json!({
        "released": released,
        "tape": tape_id,
        "instance": instance_id,
    }))
    .into_response()
}

/// 默认组策略热更新（兼容旧 /internal/policy）。
pub async fn put_policy(
    State(gw): State<Arc<Gateway>>,
    Json(policy): Json<RuntimePolicy>,
) -> Response {
    let entry = gw.router().default_entry();
    let result = entry.policy.write().map(|mut guard| {
        *guard = policy.clone();
    });
    match result {
        Ok(()) => match gw.state().update(|s| s.default_policy = Some(policy)) {
            Ok(()) => StatusCode::NO_CONTENT.into_response(),
            Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
        },
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

pub async fn list_groups(State(gw): State<Arc<Gateway>>) -> Response {
    match gw.groups().list() {
        Ok(groups) => Json(groups).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

pub async fn get_scripts(State(gw): State<Arc<Gateway>>) -> Response {
    match gw.groups().list_global_scripts() {
        Ok(scripts) => Json(scripts).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

/// 剧本健康扫描：包含常规列表无法解析出的缺失或损毁剧本。
pub async fn get_scripts_health(State(gw): State<Arc<Gateway>>) -> Response {
    match gw.script_control().health_scan() {
        Ok(list) => Json(list).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

#[derive(serde::Deserialize)]
pub struct ScriptVersionQuery {
    #[serde(default)]
    version: Option<u32>,
}

/// 剧本详情：完整内容（meta + nodes），供前端结构化节点视图。
pub async fn get_script_detail(
    State(gw): State<Arc<Gateway>>,
    Path(id): Path<String>,
    Query(query): Query<ScriptVersionQuery>,
) -> Response {
    if let Some(version) = query.version {
        return match gw.script_control().get_script(&id, Some(version)) {
            Ok(script) => Json(script).into_response(),
            Err(e) => (StatusCode::NOT_FOUND, e.to_string()).into_response(),
        };
    }
    let health = match gw.script_control().health(&id) {
        Ok(health) => health,
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    };
    match health.status {
        ScriptHealthStatus::Ok => match gw.script_control().get_script_snapshot(&id) {
            Ok(snapshot) => (
                [(header::ETAG, format!("\"{}\"", snapshot.revision))],
                Json(snapshot.script),
            )
                .into_response(),
            Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
        },
        ScriptHealthStatus::Missing => {
            (StatusCode::NOT_FOUND, format!("script {id} missing")).into_response()
        }
        ScriptHealthStatus::Corrupted => Json(serde_json::json!({
            "status": "corrupted",
            "version": health.version,
            "error": health.error,
        }))
        .into_response(),
    }
}

/// 编辑剧本：缺失 404 / 损毁 409；校验失败 422；成功 204。
pub async fn put_script(
    State(gw): State<Arc<Gateway>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(script): Json<Script>,
) -> Response {
    let health = match gw.script_control().health(&id) {
        Ok(health) => health,
        Err(error) => {
            return (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()).into_response()
        }
    };
    match health.status {
        ScriptHealthStatus::Missing => {
            return (StatusCode::NOT_FOUND, format!("script {id} missing")).into_response()
        }
        ScriptHealthStatus::Corrupted => {
            return (
                StatusCode::CONFLICT,
                health
                    .error
                    .unwrap_or_else(|| "script corrupted".to_string()),
            )
                .into_response()
        }
        ScriptHealthStatus::Ok => {}
    }
    let Some(expected_revision) = headers
        .get(header::IF_MATCH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.trim_matches('"').parse::<u64>().ok())
    else {
        return (
            StatusCode::PRECONDITION_REQUIRED,
            "missing or invalid If-Match",
        )
            .into_response();
    };
    match gw
        .script_control()
        .update_script(&id, expected_revision, script)
    {
        Ok(revision) => (
            [(header::ETAG, format!("\"{revision}\""))],
            StatusCode::NO_CONTENT,
        )
            .into_response(),
        Err(e) => match e {
            Error::NotFound(msg) => (StatusCode::NOT_FOUND, msg).into_response(),
            Error::Conflict(msg) => (StatusCode::CONFLICT, msg).into_response(),
            Error::Precondition(msg) => (StatusCode::PRECONDITION_FAILED, msg).into_response(),
            Error::Invalid(msg) => (StatusCode::UNPROCESSABLE_ENTITY, msg).into_response(),
            other => (StatusCode::INTERNAL_SERVER_ERROR, other.to_string()).into_response(),
        },
    }
}

#[derive(serde::Deserialize)]
pub struct ScriptExportQuery {
    #[serde(default = "default_provider")]
    provider: String,
}

fn default_provider() -> String {
    "openai".to_string()
}

/// 剧本导出：跨 Provider 标准 JSON 格式（recorder::format::to_json）。
/// 剧本导出：单 JSON 信封（provider + script + 可选 tool_profile 行为 sidecar），
/// 磁带作为自包含任务资产跨机迁移；sidecar 缺失时字段不出现。
pub async fn get_script_export(
    State(gw): State<Arc<Gateway>>,
    Path(id): Path<String>,
    Query(query): Query<ScriptExportQuery>,
) -> Response {
    let mut value = match gw.script_control().export_script(&id, &query.provider) {
        Ok(value) => value,
        Err(e) => return (StatusCode::NOT_FOUND, e.to_string()).into_response(),
    };
    let read_sidecar = |name: &str| -> Option<serde_json::Value> {
        gw.script_control().get_sidecar(&id, name).ok().flatten()
    };
    if let Some(profile) = read_sidecar(SIDECAR_TOOL) {
        if let Some(object) = value.as_object_mut() {
            object.insert("tool_profile".to_string(), profile);
        }
    }
    Json(value).into_response()
}

/// 剧本导入：接受导出格式（{provider, script}）或裸 Script JSON，导入为新版本。
/// 剧本导入：接受导出格式（{provider, script, tool_profile?}）或裸 Script JSON，
/// 导入为新版本；信封携带行为 sidecar 时一并还原落盘。
pub async fn post_script_import(
    State(gw): State<Arc<Gateway>>,
    Json(value): Json<serde_json::Value>,
) -> Response {
    let provider = value
        .get("provider")
        .and_then(|p| p.as_str())
        .unwrap_or("openai");
    let tool_profile = value.get("tool_profile").cloned();
    let imported = if value.get("script").is_some() {
        gw.script_control().import_script_json(&value, provider)
    } else {
        match serde_json::from_value::<Script>(value) {
            Ok(script) => gw.script_control().import_script(script),
            Err(e) => {
                return (StatusCode::BAD_REQUEST, format!("invalid script: {e}")).into_response()
            }
        }
    };
    let script = match imported {
        Ok(script) => script,
        Err(e) => return (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
    };
    if let Some(tool_profile) = tool_profile {
        if let Err(e) =
            gw.script_control()
                .put_sidecar(&script.meta.id, SIDECAR_TOOL, &tool_profile)
        {
            return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response();
        }
    }
    (StatusCode::CREATED, Json(script.meta)).into_response()
}

/// 剧本删除：移除全局仓库全部版本，并级联删除所有服务组中的同名副本。
pub async fn delete_script(State(gw): State<Arc<Gateway>>, Path(id): Path<String>) -> Response {
    match gw.script_control().delete_script(&id) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => (StatusCode::NOT_FOUND, e.to_string()).into_response(),
    }
}

pub async fn get_script_hook_plan(
    State(gw): State<Arc<Gateway>>,
    Path(id): Path<String>,
) -> Response {
    match gw.script_control().get_hook_plan(&id) {
        Ok(plan) => Json(plan).into_response(),
        Err(error) => (StatusCode::BAD_REQUEST, error.to_string()).into_response(),
    }
}

pub async fn put_script_hook_plan(
    State(gw): State<Arc<Gateway>>,
    Path(id): Path<String>,
    Json(draft): Json<HookPlanDraft>,
) -> Response {
    match gw.script_control().publish_hook_plan(&id, draft) {
        Ok(plan) => Json(plan).into_response(),
        Err(error) => (StatusCode::BAD_REQUEST, error.to_string()).into_response(),
    }
}

pub async fn delete_script_hook_plan(
    State(gw): State<Arc<Gateway>>,
    Path(id): Path<String>,
) -> Response {
    match gw.script_control().clear_hook_plan(&id) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(error) => (StatusCode::BAD_REQUEST, error.to_string()).into_response(),
    }
}

pub async fn create_group(
    State(gw): State<Arc<Gateway>>,
    Json(req): Json<CreateGroupRequest>,
) -> Response {
    match gw.groups().create(req.id, &req.config) {
        Ok(entry) => {
            let id = entry.id.clone();
            match gw.state().update(|s| {
                s.groups.insert(id.clone(), req.config.clone());
            }) {
                Ok(()) => (
                    StatusCode::CREATED,
                    Json(serde_json::json!({
                        "id": entry.id,
                        "mode_enable": entry.mode_enable(),
                    })),
                )
                    .into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
            }
        }
        Err(e) => (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
    }
}

pub async fn delete_group(State(gw): State<Arc<Gateway>>, Path(group): Path<String>) -> Response {
    match gw.groups().delete(&group) {
        Ok(()) => match gw.state().update(|s| {
            s.groups.remove(&group);
        }) {
            Ok(()) => StatusCode::NO_CONTENT.into_response(),
            Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
        },
        Err(e) => (StatusCode::NOT_FOUND, e.to_string()).into_response(),
    }
}

pub async fn get_group_policy(
    State(gw): State<Arc<Gateway>>,
    Path(group): Path<String>,
) -> Response {
    match gw.groups().get_policy(&group) {
        Ok(policy) => Json(policy).into_response(),
        Err(e) => (StatusCode::NOT_FOUND, e.to_string()).into_response(),
    }
}

pub async fn put_group_policy(
    State(gw): State<Arc<Gateway>>,
    Path(group): Path<String>,
    Json(policy): Json<RuntimePolicy>,
) -> Response {
    match gw.groups().put_policy(&group, policy.clone()) {
        Ok(()) => match gw.state().update(|s| {
            if let Some(g) = s.groups.get_mut(&group) {
                g.policy = Some(policy);
            }
        }) {
            Ok(()) => StatusCode::NO_CONTENT.into_response(),
            Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
        },
        Err(e) => (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
    }
}

#[derive(serde::Deserialize)]
pub struct CandidatesRequest {
    #[serde(default)]
    candidates: Vec<String>,
}

pub async fn get_group_scripts(
    State(gw): State<Arc<Gateway>>,
    Path(group): Path<String>,
) -> Response {
    let candidates = gw.groups().get_candidates(&group);
    let scripts = gw.groups().list_group_scripts(&group);
    match (candidates, scripts) {
        (Ok(candidates), Ok(scripts)) => Json(serde_json::json!({
            "group": group,
            "candidates": candidates,
            "scripts": scripts,
        }))
        .into_response(),
        (Err(e), _) | (_, Err(e)) => (StatusCode::NOT_FOUND, e.to_string()).into_response(),
    }
}

pub async fn put_group_scripts(
    State(gw): State<Arc<Gateway>>,
    Path(group): Path<String>,
    Json(req): Json<CandidatesRequest>,
) -> Response {
    match gw.groups().put_candidates(&group, req.candidates.clone()) {
        Ok(()) => match gw.state().update(|s| {
            if let Some(g) = s.groups.get_mut(&group) {
                g.scripts.candidates = req.candidates;
            }
        }) {
            Ok(()) => StatusCode::NO_CONTENT.into_response(),
            Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
        },
        Err(e) => (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
    }
}

#[derive(serde::Deserialize)]
pub struct ModesRequest {
    #[serde(default)]
    mode_enable: std::collections::BTreeMap<String, bool>,
}

pub async fn put_group_modes(
    State(gw): State<Arc<Gateway>>,
    Path(group): Path<String>,
    Json(req): Json<ModesRequest>,
) -> Response {
    match gw.groups().put_modes(&group, req.mode_enable.clone()) {
        Ok(()) => match gw.state().update(|s| {
            if let Some(g) = s.groups.get_mut(&group) {
                g.mode_enable = req.mode_enable;
            }
        }) {
            Ok(()) => StatusCode::NO_CONTENT.into_response(),
            Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
        },
        Err(e) => (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
    }
}

pub async fn get_governance(State(gw): State<Arc<Gateway>>) -> Response {
    Json(gw.governance().config()).into_response()
}

pub async fn put_governance(
    State(gw): State<Arc<Gateway>>,
    Json(cfg): Json<GovernanceConfig>,
) -> Response {
    match gw.governance().update(cfg.clone()) {
        Ok(()) => match gw.state().update(|s| s.governance = Some(cfg)) {
            Ok(()) => StatusCode::NO_CONTENT.into_response(),
            Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
        },
        Err(e) => (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
    }
}

pub async fn get_billing(State(gw): State<Arc<Gateway>>) -> Response {
    Json(serde_json::json!({
        "billed_tokens": gw.governance().billed_tokens(),
        "config": gw.governance().config(),
    }))
    .into_response()
}

#[derive(serde::Deserialize)]
pub struct TelemetryQuery {
    #[serde(default)]
    limit: Option<usize>,
}

pub async fn get_telemetry(
    State(gw): State<Arc<Gateway>>,
    Query(query): Query<TelemetryQuery>,
) -> Response {
    Json(
        gw.telemetry_reader()
            .recent_events(query.limit.unwrap_or(100)),
    )
    .into_response()
}

/// 运行一次自校准（FR-14），返回定时误差报告。
pub async fn get_calibration() -> Response {
    let report = run_timing_calibration(&CalibrationConfig {
        samples: 50,
        interval_ms: 1,
    })
    .await;
    Json(report).into_response()
}

/// AcTrail 同步抓取偏好快照（runner 录放包装开关）。
pub async fn get_actrail_preference(State(gw): State<Arc<Gateway>>) -> Response {
    match gw.actrail().get() {
        Ok(preference) => Json(preference).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

pub async fn get_vcr_policy(State(gw): State<Arc<Gateway>>) -> Response {
    let Some(vcr) = gw.vcr() else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            "vcr service not wired".to_string(),
        )
            .into_response();
    };
    match vcr.policy() {
        Ok(policy) => Json(policy).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

/// VCR 运行时策略热更新：record run 前切 `mode=record, session=<tape_id>`，
/// replay run 前切回 `mode=replay`（session 复用录制磁带名）。
pub async fn put_vcr_policy(
    State(gw): State<Arc<Gateway>>,
    Json(policy): Json<crate::vcr::VcrPolicy>,
) -> Response {
    let Some(vcr) = gw.vcr() else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            "vcr service not wired".to_string(),
        )
            .into_response();
    };
    match vcr.set_policy(policy) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
    }
}

/// AcTrail 偏好热更新：前端录制界面开关，落盘 data/actrail-preference.json。
pub async fn put_actrail_preference(
    State(gw): State<Arc<Gateway>>,
    Json(preference): Json<ActrailPreference>,
) -> Response {
    match gw.actrail().set(preference) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

const SIDECAR_TOOL: &str = "tool-profile";

/// AcTrail 行为时间片归档：外部编排完成后 PUT 进磁带 sidecar。
pub async fn put_tool_profile(
    State(gw): State<Arc<Gateway>>,
    Path(id): Path<String>,
    Json(summary): Json<ToolSidecar>,
) -> Response {
    if gw.script_control().get_script_snapshot(&id).is_err() {
        return (StatusCode::NOT_FOUND, format!("script {id} not found")).into_response();
    }
    let value = match serde_json::to_value(&summary) {
        Ok(value) => value,
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    };
    match gw.script_control().put_sidecar(&id, SIDECAR_TOOL, &value) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

/// 读取磁带的 AcTrail 行为 sidecar（缺失为 null）。
pub async fn get_tool_profile(State(gw): State<Arc<Gateway>>, Path(id): Path<String>) -> Response {
    let profile = gw
        .script_control()
        .get_sidecar(&id, SIDECAR_TOOL)
        .ok()
        .flatten();
    Json(serde_json::json!({ "profile": profile })).into_response()
}

/// 会话负载画像：磁带 LLM 节点 + AcTrail sidecar 合并分析。
pub async fn get_session_profile(
    State(gw): State<Arc<Gateway>>,
    Path(id): Path<String>,
) -> Response {
    let snapshot = match gw.script_control().get_script_snapshot(&id) {
        Ok(snapshot) => snapshot,
        Err(_) => return (StatusCode::NOT_FOUND, format!("script {id} not found")).into_response(),
    };
    let tool = gw
        .script_control()
        .get_sidecar(&id, SIDECAR_TOOL)
        .ok()
        .flatten()
        .and_then(|value| serde_json::from_value::<ToolSidecar>(value).ok());
    Json(build_profile(&snapshot.script, tool.as_ref())).into_response()
}

#[derive(serde::Deserialize)]
pub struct ActrailCaptureRequest {
    #[serde(default)]
    pub trace_name: Option<String>,
}

/// 行为捕获：从 actrailweb 拉取 trace，转换为 sidecar 归档进磁带。
pub async fn post_actrail_capture(
    State(gw): State<Arc<Gateway>>,
    Path(id): Path<String>,
    Json(req): Json<ActrailCaptureRequest>,
) -> Response {
    let snapshot = match gw.script_control().get_script_snapshot(&id) {
        Ok(snapshot) => snapshot,
        Err(_) => return (StatusCode::NOT_FOUND, format!("script {id} not found")).into_response(),
    };
    let client = gw.actrail_capture();
    if !client.configured() {
        return (
            StatusCode::PRECONDITION_FAILED,
            "actrail capture not configured (recorder.actrail.capture.api_url empty)".to_string(),
        )
            .into_response();
    }
    let trace_name = req.trace_name.clone().unwrap_or_else(|| id.clone());
    let sidecar = match capture_sidecar(
        client,
        "record",
        &trace_name,
        &snapshot.script,
        SystemClock.now_us(),
    )
    .await
    {
        Ok(sidecar) => sidecar,
        Err(Error::NotFound(message)) => return (StatusCode::NOT_FOUND, message).into_response(),
        Err(e) => return (StatusCode::BAD_GATEWAY, e.to_string()).into_response(),
    };
    let summary = serde_json::json!({
        "mode": sidecar.mode,
        "trace_id": sidecar.trace_id,
        "trace_name": trace_name,
        "sidecar": SIDECAR_TOOL,
        "tool_spans": sidecar.tool_spans.len(),
        "agent_spans": sidecar.agent_spans.len(),
        "llm_spans": sidecar.llm_spans.len(),
        "session_span_us": sidecar.session_span_us,
    });
    let value = match serde_json::to_value(&sidecar) {
        Ok(value) => value,
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    };
    match gw.script_control().put_sidecar(&id, SIDECAR_TOOL, &value) {
        Ok(()) => Json(summary).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

pub async fn list_upstreams(State(gw): State<Arc<Gateway>>) -> Response {
    match gw.account_control().list_upstreams().await {
        Ok(upstreams) => Json(upstreams).into_response(),
        Err(error) => (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()).into_response(),
    }
}

pub async fn create_upstream(
    State(gw): State<Arc<Gateway>>,
    Json(input): Json<UpstreamInput>,
) -> Response {
    match gw.account_control().register_upstream(input).await {
        Ok(upstream) => (StatusCode::CREATED, Json(upstream)).into_response(),
        Err(error) => (StatusCode::BAD_REQUEST, error.to_string()).into_response(),
    }
}

pub async fn replace_upstream(
    State(gw): State<Arc<Gateway>>,
    Path(id): Path<String>,
    Json(input): Json<UpstreamInput>,
) -> Response {
    match gw.account_control().replace_upstream(&id, input).await {
        Ok(upstream) => Json(upstream).into_response(),
        Err(error) => (StatusCode::BAD_REQUEST, error.to_string()).into_response(),
    }
}

pub async fn delete_upstream(State(gw): State<Arc<Gateway>>, Path(id): Path<String>) -> Response {
    match gw.account_control().remove_upstream(&id).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(error) => (StatusCode::BAD_REQUEST, error.to_string()).into_response(),
    }
}

pub async fn set_default_upstream(
    State(gw): State<Arc<Gateway>>,
    Path(id): Path<String>,
) -> Response {
    match gw.account_control().set_default_upstream(&id).await {
        Ok(upstream) => Json(upstream).into_response(),
        Err(error) => (StatusCode::BAD_REQUEST, error.to_string()).into_response(),
    }
}

pub async fn test_upstream(State(gw): State<Arc<Gateway>>, Path(id): Path<String>) -> Response {
    match gw.account_control().test_upstream(&id).await {
        Ok(report) => Json(report).into_response(),
        Err(error) => (StatusCode::BAD_GATEWAY, error.to_string()).into_response(),
    }
}
