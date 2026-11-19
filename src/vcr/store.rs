use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock, Weak};

use base64::Engine;

use crate::common::helpers::error::{Error, Result};

use super::model::VcrEntry;

fn lock_err(_: impl std::fmt::Display) -> Error {
    Error::Internal("vcr store lock poisoned".into())
}

/// VCR 磁带落盘：`<root>/<session>/<host>/entries.jsonl`。
/// 仿 script_store：JSONL 逐行追加（录制增量写、容忍半行），同一 (session, host)
/// 共享一把写锁；回放索引带内存缓存（回放态磁带不可变，session 切换换 key 自然失效）。
pub struct VcrStore {
    root: PathBuf,
    write_locks: Arc<Mutex<HashMap<String, Weak<Mutex<()>>>>>,
    index_cache: RwLock<HashMap<String, Arc<HashMap<String, Vec<VcrEntry>>>>>,
}

impl VcrStore {
    pub fn open(root: &str) -> Result<Self> {
        // 目录延后到首次 append 时创建（构造无副作用，惰性服务零落盘）
        Ok(Self {
            root: PathBuf::from(root),
            write_locks: Arc::new(Mutex::new(HashMap::new())),
            index_cache: RwLock::new(HashMap::new()),
        })
    }

    fn entries_path(&self, session: &str, host: &str) -> PathBuf {
        self.root.join(session).join(host).join("entries.jsonl")
    }

    fn host_lock(&self, session: &str, host: &str) -> Result<Arc<Mutex<()>>> {
        let key = format!("{session}\x1f{host}");
        let mut locks = self.write_locks.lock().map_err(lock_err)?;
        if let Some(lock) = locks.get(&key).and_then(Weak::upgrade) {
            return Ok(lock);
        }
        let lock = Arc::new(Mutex::new(()));
        locks.insert(key, Arc::downgrade(&lock));
        Ok(lock)
    }

    /// 录制追加一条 entry（增量 JSONL，崩溃安全：半行仅损失当条）。
    pub fn append(&self, session: &str, host: &str, entry: &VcrEntry) -> Result<()> {
        let lock = self.host_lock(session, host)?;
        let _guard = lock.lock().map_err(lock_err)?;
        let path = self.entries_path(session, host);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut file = OpenOptions::new().create(true).append(true).open(&path)?;
        let line = serde_json::to_vec(entry)?;
        file.write_all(&line)?;
        file.write_all(b"\n")?;
        Ok(())
    }

    /// 读取某 (session, host) 的全部 entries（容忍半行跳过）。
    pub fn load(&self, session: &str, host: &str) -> Result<Vec<VcrEntry>> {
        let path = self.entries_path(session, host);
        if !path.exists() {
            return Ok(Vec::new());
        }
        let raw = fs::read_to_string(path)?;
        let mut entries = Vec::new();
        for line in raw.lines() {
            if line.trim().is_empty() {
                continue;
            }
            match serde_json::from_str::<VcrEntry>(line) {
                Ok(entry) => entries.push(entry),
                Err(_) => tracing::warn!(session, host, "skip malformed vcr entry line"),
            }
        }
        Ok(entries)
    }

    /// 枚举某 session 下已落盘的全部 host 目录（不存在返回空）。
    pub fn list_hosts(&self, session: &str) -> Result<Vec<String>> {
        let dir = self.root.join(session);
        if !dir.is_dir() {
            return Ok(Vec::new());
        }
        let mut hosts = Vec::new();
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                if let Some(host) = entry.file_name().to_str() {
                    hosts.push(host.to_string());
                }
            }
        }
        Ok(hosts)
    }

    /// 回放索引：指纹 → 同指纹条目列表（同指纹多条按录入顺序）。
    pub fn index(&self, session: &str, host: &str) -> Result<Arc<HashMap<String, Vec<VcrEntry>>>> {
        let cache_key = format!("{session}\x1f{host}");
        if let Some(index) = self.index_cache.read().map_err(lock_err)?.get(&cache_key) {
            return Ok(index.clone());
        }
        let mut index: HashMap<String, Vec<VcrEntry>> = HashMap::new();
        for entry in self.load(session, host)? {
            index
                .entry(entry.fingerprint.clone())
                .or_default()
                .push(entry);
        }
        let index = Arc::new(index);
        self.index_cache
            .write()
            .map_err(lock_err)?
            .insert(cache_key, index.clone());
        Ok(index)
    }
}

/// body 的 base64 编解码（VcrEntry 唯一二进制字段）。
pub fn encode_body(body: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(body)
}

pub fn decode_body(encoded: &str) -> Result<Vec<u8>> {
    base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .map_err(|e| Error::Invalid(format!("vcr entry body base64: {e}")))
}
