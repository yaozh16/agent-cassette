//! Recorded scripts, trajectories and request bodies used by flow tests.
use agent_cassette::common::contracts::script::{
    MatchKey, RecordedChunk, RecordedResponseData, Script, ScriptMeta, ScriptNode,
};
pub fn sample_script() -> Script {
    Script {
        meta: ScriptMeta {
            id: "s1".to_string(),
            name: "sample".to_string(),
            version: 1,
            created_at_us: 0,
            node_count: 1,
            source_session: None,
            provider: Some("dashscope".to_string()),
            model: Some("GLM-5.2".to_string()),
            tags: vec![],
        },
        nodes: vec![ScriptNode {
            match_key: MatchKey::Prefix("hello".to_string()),
            response: RecordedResponseData {
                started_at_us: None,
                total_duration_us: None,
                chunks: vec![
                    RecordedChunk {
                        raw: None,
                        delta: "你".to_string(),
                        ts_ms: 0,
                        tool_calls: vec![],
                    },
                    RecordedChunk {
                        raw: None,
                        delta: "好".to_string(),
                        ts_ms: 0,
                        tool_calls: vec![],
                    },
                ],
                ttft_ms: 5,
                tpot_ms: Some(5.0),
                prompt_tokens: None,
                cached_tokens: None,
                output_tokens: Some(2),
                output_duration_us: Some(5_000),
                finish_reason: Some("stop".to_string()),
            },
            hook: None,
            weight: 1.0,
        }],
        request_raw: None,
    }
}

pub fn group_chat_body() -> serde_json::Value {
    chat_body_for_model("GLM-5.2")
}

pub fn chat_body_for_model(model: &str) -> serde_json::Value {
    serde_json::json!({
        "model": model,
        "messages": [{"role": "user", "content": "hello world"}],
        "stream": true
    })
}

/// 带绝对到达时刻的最小录制轨迹（画像/录制字段落盘测试用）。
pub fn sample_trajectory(
    session_id: &str,
    started_at_us: Option<u64>,
) -> agent_cassette::recorder::session::Trajectory {
    agent_cassette::recorder::session::Trajectory {
        started_at_us,
        session_id: session_id.to_string(),
        group: String::new(),
        provider: "dashscope".to_string(),
        model: "GLM-5.2".to_string(),
        request: agent_cassette::common::contracts::request::NormalizedRequest {
            model: "GLM-5.2".to_string(),
            role_seq: vec!["user".to_string()],
            content_sig: format!("sig-{session_id}"),
            has_tools: false,
        },
        request_raw: None,
        chunks: vec![agent_cassette::recorder::session::ChunkRecord {
            raw: None,
            delta: "hi".to_string(),
            ts_ms: 5,
            tool_calls: vec![],
        }],
        ttft_ms: 5,
        tpot_ms: Some(1.0),
        prompt_tokens: Some(10),
        cached_tokens: None,
        output_tokens: Some(2),
        output_duration_us: Some(5_000),
        total_duration_us: Some(20_000),
        finish_reason: Some("stop".to_string()),
        hook_operation: None,
    }
}
