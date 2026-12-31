use std::sync::{Arc, OnceLock};

use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;

use crate::common::config::Config;
use crate::common::contracts::hook::HookPlanDraft;
use crate::common::contracts::script::Script;
use crate::common::helpers::error::Error;
use crate::config::AppConfig;
use crate::control::group::CreateGroupRequest;
use crate::control::runtime::policy::RuntimePolicy;
use crate::script_store::ScriptHealthStatus;

use super::super::Gateway;
use super::resources::SIDECAR_TOOL;

/// 配置 root schema（AppConfig::schema()）：web 按 `#/$defs/<Type>` 取子 schema 动态渲染。
pub async fn get_schema(State(gw): State<Arc<Gateway>>) -> Response {
    static SCHEMA: OnceLock<serde_json::Value> = OnceLock::new();
    let schema = SCHEMA.get_or_init(|| serde_json::Value::from(AppConfig::schema()));
    // 每个服务实例从实际引擎补充启动值，不修改缓存的静态 schema。
    let mut schema = schema.clone();
    if let Some(engine) = gw.replay_engine() {
        schema["$defs"]["RuntimePolicy"]["properties"]["matcher_select"]["x-startup-value"] =
            serde_json::json!(engine.startup_selection());
        schema["$defs"]["RuntimePolicy"]["properties"]["model"]["x-startup-value"] =
            serde_json::json!(engine.startup_model());
    }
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
    mode_enable: crate::gateway::router::ModeEnable,
}

pub async fn put_group_modes(
    State(gw): State<Arc<Gateway>>,
    Path(group): Path<String>,
    Json(req): Json<ModesRequest>,
) -> Response {
    match gw.groups().put_modes(&group, req.mode_enable.clone()) {
        Ok(()) => match gw.state().update(|s| {
            if group == "default" {
                s.default_mode_enable = Some(req.mode_enable);
            } else if let Some(g) = s.groups.get_mut(&group) {
                g.mode_enable = req.mode_enable;
            }
        }) {
            Ok(()) => StatusCode::NO_CONTENT.into_response(),
            Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
        },
        Err(e) => (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
    }
}
