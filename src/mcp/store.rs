//! MCP 磁带存储：{root}/{session}/v{N}.meta.json + v{N}.calls.jsonl。
//!
//! 录制就地追加（同 session 追加到当前版本），与 script_store 的原子写
//! 约定一致（tmp + rename）；calls.jsonl 每行一条 McpCallRecord。

use std::fs;
use std::path::PathBuf;

use crate::common::contracts::mcp::{McpCallRecord, McpTapeMeta};
use crate::common::helpers::error::{Error, Result};
use crate::common::helpers::validate_id;

pub struct McpStore {
    root: PathBuf,
}

impl McpStore {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    fn session_dir(&self, session_id: &str) -> Result<PathBuf> {
        validate_id(session_id)?;
        Ok(self.root.join(session_id))
    }

    fn meta_path(&self, session_id: &str) -> Result<PathBuf> {
        let version = self.latest_version(session_id)?;
        Ok(self
            .session_dir(session_id)?
            .join(format!("v{version}.meta.json")))
    }

    fn calls_path(&self, session_id: &str) -> Result<PathBuf> {
        let version = self.latest_version(session_id)?;
        Ok(self
            .session_dir(session_id)?
            .join(format!("v{version}.calls.jsonl")))
    }

    fn latest_version(&self, session_id: &str) -> Result<u32> {
        let dir = self.session_dir(session_id)?;
        if !dir.is_dir() {
            return Err(Error::NotFound(format!("mcp tape {session_id}")));
        }
        let mut latest = 0u32;
        for entry in fs::read_dir(&dir)? {
            let name = entry?.file_name().to_string_lossy().to_string();
            if let Some(stem) = name.strip_suffix(".meta.json") {
                if let Ok(version) = stem.trim_start_matches('v').parse::<u32>() {
                    latest = latest.max(version);
                }
            }
        }
        if latest == 0 {
            return Err(Error::NotFound(format!("mcp tape {session_id}")));
        }
        Ok(latest)
    }

    /// 首帧到达时建带（v1）。
    fn ensure_tape(&self, session_id: &str) -> Result<()> {
        let dir = self.session_dir(session_id)?;
        if dir.join("v1.meta.json").exists() {
            return Ok(());
        }
        fs::create_dir_all(&dir)?;
        let meta = McpTapeMeta {
            session_id: session_id.to_string(),
            version: 1,
            call_count: 0,
            created_at_us: now_us(),
        };
        write_atomic(
            &dir.join("v1.meta.json"),
            &serde_json::to_vec_pretty(&meta)?,
        )?;
        write_atomic(&dir.join("v1.calls.jsonl"), b"")?;
        Ok(())
    }

    /// 追加一条调用并更新元数据计数。
    pub fn append_call(&self, session_id: &str, record: &McpCallRecord) -> Result<()> {
        self.ensure_tape(session_id)?;
        let dir = self.session_dir(session_id)?;
        let line = serde_json::to_vec(record)?;
        let mut lines = fs::OpenOptions::new()
            .append(true)
            .open(dir.join(format!("v{}.calls.jsonl", self.latest_version(session_id)?)))?;
        use std::io::Write;
        lines.write_all(&line)?;
        lines.write_all(b"\n")?;
        lines.flush()?;
        if let Ok(mut meta) = self.load_meta(session_id) {
            meta.call_count += 1;
            write_atomic(
                &dir.join(format!("v{}.meta.json", meta.version)),
                &serde_json::to_vec_pretty(&meta)?,
            )?;
        }
        Ok(())
    }

    fn load_meta(&self, session_id: &str) -> Result<McpTapeMeta> {
        let path = self.meta_path(session_id)?;
        let data = fs::read(&path)?;
        Ok(serde_json::from_slice(&data)?)
    }

    /// 读取当前版本全部调用记录（容错解析：坏行跳过）。
    pub fn load_calls(&self, session_id: &str) -> Result<Vec<McpCallRecord>> {
        let path = self.calls_path(session_id)?;
        if !path.exists() {
            return Err(Error::NotFound(format!("mcp tape {session_id}")));
        }
        let mut calls = Vec::new();
        for line in fs::read_to_string(&path)?.lines() {
            if line.trim().is_empty() {
                continue;
            }
            if let Ok(record) = serde_json::from_str::<McpCallRecord>(line) {
                calls.push(record);
            }
        }
        Ok(calls)
    }

    pub fn tape_snapshot(&self, session_id: &str) -> Result<(McpTapeMeta, Vec<McpCallRecord>)> {
        Ok((self.load_meta(session_id)?, self.load_calls(session_id)?))
    }
}

fn write_atomic(path: &std::path::Path, data: &[u8]) -> Result<()> {
    let tmp = path.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
    fs::write(&tmp, data)?;
    fs::rename(&tmp, path)?;
    Ok(())
}

fn now_us() -> u64 {
    use crate::common::helpers::time::{Clock, SystemClock};
    SystemClock.now_us()
}
