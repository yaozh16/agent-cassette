use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock, Weak};

use serde::{Deserialize, Serialize};

use crate::common::contracts::protocol::LlmRequest;
use crate::common::contracts::script::{Script, ScriptMeta, ScriptNode};
use crate::common::helpers::error::{Error, Result};

use super::config::ScriptStoreConfig;
use super::edit::{lock_err, validate_strict_nodes};
use super::meta::MetaIndex;
use super::{ScriptHealth, ScriptSnapshot, ScriptStore};

#[derive(Serialize, Deserialize)]
struct MetaEnvelope {
    meta: ScriptMeta,
    #[serde(default)]
    revision: u64,
    /// 保留触发录制的原始 LLM 请求，供 actrail-kv 等外部采集链路消费。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    request_raw: Option<LlmRequest>,
}

pub struct FileScriptStore {
    root: PathBuf,
    index: Arc<RwLock<MetaIndex>>,
    revision: Arc<AtomicU64>,
    /// 录制实时合并用的节点缓存（避免每次追加重读整份 nodes.jsonl，长会话 O(N) -> O(1)）。
    live_nodes: Arc<Mutex<HashMap<String, (u32, Vec<ScriptNode>)>>>,
    /// 同一剧本的普通写、录制追加、条件编辑和删除共享该锁。
    write_locks: Arc<Mutex<HashMap<String, Weak<Mutex<()>>>>>,
    write_lock_gc_tick: AtomicU64,
}

const LIVE_CACHE_CAP: usize = 16;
const WRITE_LOCKS_GC_THRESHOLD: usize = 8192;

impl FileScriptStore {
    pub fn open(cfg: &ScriptStoreConfig) -> Result<Arc<dyn ScriptStore>> {
        fs::create_dir_all(&cfg.root)?;
        let store = Self {
            root: cfg.root.clone(),
            index: Arc::new(RwLock::new(MetaIndex::default())),
            revision: Arc::new(AtomicU64::new(0)),
            live_nodes: Arc::new(Mutex::new(HashMap::new())),
            write_locks: Arc::new(Mutex::new(HashMap::new())),
            write_lock_gc_tick: AtomicU64::new(0),
        };
        store.rebuild_index()?;
        Ok(Arc::new(store))
    }

    fn meta_path(&self, id: &str, version: u32) -> PathBuf {
        self.root.join(id).join(format!("v{version}.meta.json"))
    }

    fn nodes_path(&self, id: &str, version: u32) -> PathBuf {
        self.root.join(id).join(format!("v{version}.nodes.jsonl"))
    }

    fn script_lock(&self, id: &str) -> Result<Arc<Mutex<()>>> {
        let mut locks = self.write_locks.lock().map_err(lock_err)?;
        if self.write_lock_gc_tick.fetch_add(1, Ordering::Relaxed) % WRITE_LOCKS_GC_THRESHOLD as u64
            == 0
        {
            locks.retain(|_, lock| lock.strong_count() > 0);
        }
        if let Some(lock) = locks.get(id).and_then(Weak::upgrade) {
            return Ok(lock);
        }
        let lock = Arc::new(Mutex::new(()));
        locks.insert(id.to_string(), Arc::downgrade(&lock));
        Ok(lock)
    }

    fn next_storage_revision(&self, id: &str, version: u32) -> u64 {
        self.read_envelope(id, version)
            .map(|envelope| envelope.revision.saturating_add(1))
            .unwrap_or(1)
    }

    fn write_meta(
        &self,
        meta: &ScriptMeta,
        revision: u64,
        request_raw: Option<&LlmRequest>,
    ) -> Result<()> {
        let path = self.meta_path(&meta.id, meta.version);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let envelope = MetaEnvelope {
            meta: meta.clone(),
            revision,
            request_raw: request_raw.cloned(),
        };
        let data = serde_json::to_vec_pretty(&envelope)?;
        let tmp = path.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
        fs::write(&tmp, data)?;
        fs::rename(&tmp, &path)?;
        Ok(())
    }

    fn write_nodes(&self, id: &str, version: u32, nodes: &[ScriptNode]) -> Result<()> {
        let path = self.nodes_path(id, version);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut buf = Vec::new();
        for node in nodes {
            buf.extend(serde_json::to_vec(node)?);
            buf.push(b'\n');
        }
        let tmp = path.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
        fs::write(&tmp, buf)?;
        fs::rename(&tmp, &path)?;
        Ok(())
    }

    fn append_nodes(&self, id: &str, version: u32, nodes: &[ScriptNode]) -> Result<()> {
        let path = self.nodes_path(id, version);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut f = OpenOptions::new().create(true).append(true).open(&path)?;
        for node in nodes {
            let line = serde_json::to_vec(node)?;
            f.write_all(&line)?;
            f.write_all(b"\n")?;
        }
        Ok(())
    }

    fn read_envelope(&self, id: &str, version: u32) -> Result<MetaEnvelope> {
        let path = self.meta_path(id, version);
        let data = fs::read(path)?;
        Ok(serde_json::from_slice(&data)?)
    }

    fn read_nodes(&self, id: &str, version: u32) -> Result<Vec<ScriptNode>> {
        let path = self.nodes_path(id, version);
        let raw = fs::read_to_string(path)?;
        let mut nodes = Vec::new();
        for line in raw.lines() {
            if line.trim().is_empty() {
                continue;
            }
            match serde_json::from_str::<ScriptNode>(line) {
                Ok(node) => nodes.push(node),
                Err(_) => {
                    // 容忍崩溃遗留的半行，跳过
                    tracing::warn!(id, version, "skip malformed node line");
                }
            }
        }
        Ok(nodes)
    }

    /// 严格逐行解析：任一节点行损坏即报错（编辑 / 健康检查用，不跳过）。
    fn read_nodes_strict(&self, id: &str, version: u32) -> Result<Vec<ScriptNode>> {
        let path = self.nodes_path(id, version);
        let raw = fs::read_to_string(path)?;
        let mut nodes = Vec::new();
        for (lineno, line) in raw.lines().enumerate() {
            if line.trim().is_empty() {
                continue;
            }
            let node: ScriptNode = serde_json::from_str(line).map_err(|e| {
                Error::Invalid(format!(
                    "script {id} v{version} node line {} malformed: {e}",
                    lineno + 1
                ))
            })?;
            nodes.push(node);
        }
        Ok(nodes)
    }

    /// 取旧节点：优先 live 缓存，未命中回退读文件（并缓存）。
    fn old_nodes(&self, id: &str, version: u32) -> Result<Vec<ScriptNode>> {
        if let Ok(cache) = self.live_nodes.lock() {
            if let Some((v, nodes)) = cache.get(id) {
                if *v == version {
                    return Ok(nodes.clone());
                }
            }
        }
        self.read_nodes(id, version)
    }

    fn cache_live_nodes(&self, id: &str, version: u32, nodes: Vec<ScriptNode>) {
        if let Ok(mut cache) = self.live_nodes.lock() {
            cache.insert(id.to_string(), (version, nodes));
            if cache.len() > LIVE_CACHE_CAP {
                if let Some(key) = cache.keys().next().cloned() {
                    cache.remove(&key);
                }
            }
        }
    }

    fn drop_live_nodes(&self, id: &str) {
        if let Ok(mut cache) = self.live_nodes.lock() {
            cache.remove(id);
        }
    }

    fn sidecar_path(&self, id: &str, name: &str) -> Result<PathBuf> {
        crate::common::helpers::validate_id(id)?;
        if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            return Err(Error::Invalid(format!("invalid sidecar name {name:?}")));
        }
        Ok(self.root.join(id).join(format!("{name}.json")))
    }

    fn rebuild_index(&self) -> Result<()> {
        let mut metas = Vec::new();
        for entry in fs::read_dir(&self.root).into_iter().flatten().flatten() {
            let dir = entry.path();
            if !dir.is_dir() {
                continue;
            }
            for file in fs::read_dir(&dir).into_iter().flatten().flatten() {
                let name = file.file_name().to_string_lossy().to_string();
                if name.ends_with(".meta.json") {
                    if let Ok(data) = fs::read(file.path()) {
                        if let Ok(envelope) = serde_json::from_slice::<MetaEnvelope>(&data) {
                            metas.push(envelope.meta);
                        }
                    }
                }
            }
        }
        let mut index = self.index.write().map_err(lock_err)?;
        for meta in metas {
            index.upsert(meta);
        }
        Ok(())
    }

    /// 全量写（导入 / 组复制 / 首建）：meta + 全部节点行，原子替换。
    fn write_script_locked(&self, script: &Script, bump: bool) -> Result<u64> {
        let mut script = script.clone();
        script.meta.node_count = script.nodes.len();
        let storage_revision = self.next_storage_revision(&script.meta.id, script.meta.version);
        self.write_nodes(&script.meta.id, script.meta.version, &script.nodes)?;
        self.write_meta(&script.meta, storage_revision, script.request_raw.as_ref())?;
        if bump {
            self.revision.fetch_add(1, Ordering::Relaxed);
        }
        self.index
            .write()
            .map_err(lock_err)?
            .upsert(script.meta.clone());
        self.drop_live_nodes(&script.meta.id);
        Ok(storage_revision)
    }
}

impl ScriptStore for FileScriptStore {
    fn put_script(&self, script: &Script) -> Result<()> {
        crate::common::helpers::validate_id(&script.meta.id)?;
        let lock = self.script_lock(&script.meta.id)?;
        let _guard = lock.lock().map_err(lock_err)?;
        self.write_script_locked(script, true).map(|_| ())
    }

    /// 录制实时写入：已有剧本时增量追加新节点（O(1) 写放大），
    /// 仅当出现同键替换或剧本不存在时回退整文件写；不递增回放索引 revision。
    fn put_script_live(&self, script: &Script) -> Result<()> {
        self.merge_script_live(script).map(|_| ())
    }

    fn merge_script_live(&self, incoming: &Script) -> Result<Script> {
        crate::common::helpers::validate_id(&incoming.meta.id)?;
        let id = &incoming.meta.id;
        let lock = self.script_lock(id)?;
        let _guard = lock.lock().map_err(lock_err)?;
        let mut script = match self.latest_version(id) {
            Ok(version) => {
                let envelope = self.read_envelope(id, version)?;
                let nodes = self.read_nodes(id, version)?;
                self.cache_live_nodes(id, version, nodes.clone());
                super::edit::merge_recording(
                    Script {
                        meta: envelope.meta,
                        nodes,
                        request_raw: envelope.request_raw.clone(),
                    },
                    incoming,
                )
            }
            Err(Error::NotFound(_)) => {
                let mut created = incoming.clone();
                created.meta.version = 1;
                created
            }
            Err(error) => return Err(error),
        };
        script.meta.node_count = script.nodes.len();
        let exists = self.latest_version(id).is_ok();
        if !exists {
            self.write_script_locked(&script, false)?;
            self.cache_live_nodes(id, script.meta.version, script.nodes.clone());
            return Ok(script);
        }
        let old_nodes = self.old_nodes(id, script.meta.version)?;
        let old_keys: std::collections::HashSet<String> = old_nodes
            .iter()
            .map(|node| super::edit::match_key_repr(&node.match_key))
            .collect();
        let replaced = script.nodes.iter().any(|node| {
            let key = super::edit::match_key_repr(&node.match_key);
            old_nodes.iter().any(|old| {
                super::edit::match_key_repr(&old.match_key) == key
                    && serde_json::to_vec(old).ok() != serde_json::to_vec(node).ok()
            })
        });
        let fresh: Vec<ScriptNode> = script
            .nodes
            .iter()
            .filter(|node| !old_keys.contains(&super::edit::match_key_repr(&node.match_key)))
            .cloned()
            .collect();
        if replaced {
            self.write_script_locked(&script, false)?;
        } else {
            self.append_nodes(id, script.meta.version, &fresh)?;
            let storage_revision = self.next_storage_revision(id, script.meta.version);
            self.write_meta(&script.meta, storage_revision, script.request_raw.as_ref())?;
            self.index
                .write()
                .map_err(lock_err)?
                .upsert(script.meta.clone());
        }
        self.cache_live_nodes(id, script.meta.version, script.nodes.clone());
        Ok(script)
    }

    fn get_script(&self, id: &str, version: Option<u32>) -> Result<Script> {
        crate::common::helpers::validate_id(id)?;
        let lock = self.script_lock(id)?;
        let _guard = lock.lock().map_err(lock_err)?;
        let version = match version {
            Some(v) => v,
            None => {
                let v = self.index.read().map_err(lock_err)?.latest_version(id);
                if v == 0 {
                    return Err(Error::NotFound(format!("script {id}")));
                }
                v
            }
        };
        let envelope = self.read_envelope(id, version)?;
        let nodes = self.read_nodes(id, version)?;
        Ok(Script {
            meta: envelope.meta,
            nodes,
            request_raw: envelope.request_raw.clone(),
        })
    }

    fn get_script_strict(&self, id: &str, version: Option<u32>) -> Result<Script> {
        crate::common::helpers::validate_id(id)?;
        let lock = self.script_lock(id)?;
        let _guard = lock.lock().map_err(lock_err)?;
        let version = match version {
            Some(v) => v,
            None => {
                let v = self.index.read().map_err(lock_err)?.latest_version(id);
                if v == 0 {
                    return Err(Error::NotFound(format!("script {id}")));
                }
                v
            }
        };
        let envelope = self.read_envelope(id, version)?;
        let nodes = self.read_nodes_strict(id, version)?;
        validate_strict_nodes(id, version, &envelope.meta, &nodes)?;
        Ok(Script {
            meta: envelope.meta,
            nodes,
            request_raw: envelope.request_raw.clone(),
        })
    }

    fn get_script_snapshot(&self, id: &str) -> Result<ScriptSnapshot> {
        crate::common::helpers::validate_id(id)?;
        let lock = self.script_lock(id)?;
        let _guard = lock.lock().map_err(lock_err)?;
        let version = self.latest_version(id)?;
        let envelope = self.read_envelope(id, version)?;
        let nodes = self.read_nodes_strict(id, version)?;
        validate_strict_nodes(id, version, &envelope.meta, &nodes)?;
        Ok(ScriptSnapshot {
            script: Script {
                meta: envelope.meta,
                nodes,
                request_raw: envelope.request_raw.clone(),
            },
            revision: envelope.revision,
        })
    }

    fn replace_script(
        &self,
        id: &str,
        expected_revision: u64,
        script: &Script,
    ) -> Result<ScriptSnapshot> {
        crate::common::helpers::validate_id(id)?;
        if script.meta.id != id {
            return Err(Error::Invalid(format!(
                "body meta.id {} != path id {id}",
                script.meta.id
            )));
        }
        let lock = self.script_lock(id)?;
        let _guard = lock.lock().map_err(lock_err)?;
        let version = self.latest_version(id)?;
        let current = self.read_envelope(id, version)?;
        if current.revision != expected_revision {
            return Err(Error::Precondition(format!(
                "script {id} changed: expected revision {expected_revision}, current {}",
                current.revision
            )));
        }
        if script.meta.version != current.meta.version {
            return Err(Error::Invalid(format!(
                "version {} != current {} (edit in place, version immutable)",
                script.meta.version, current.meta.version
            )));
        }
        self.write_script_locked(script, true)?;
        let envelope = self.read_envelope(id, version)?;
        let nodes = self.read_nodes_strict(id, version)?;
        validate_strict_nodes(id, version, &envelope.meta, &nodes)?;
        Ok(ScriptSnapshot {
            script: Script {
                meta: envelope.meta,
                nodes,
                request_raw: envelope.request_raw.clone(),
            },
            revision: envelope.revision,
        })
    }

    fn script_health(&self, id: &str) -> Result<ScriptHealth> {
        crate::common::helpers::validate_id(id)?;
        let lock = self.script_lock(id)?;
        let _guard = lock.lock().map_err(lock_err)?;
        super::health::script_health(&self.root, id)
    }

    fn health_scan(&self) -> Result<Vec<ScriptHealth>> {
        let mut out = Vec::new();
        for entry in fs::read_dir(&self.root)? {
            let entry = entry?;
            if !entry.path().is_dir() {
                continue;
            }
            let Some(id) = entry.file_name().to_str().map(str::to_string) else {
                continue;
            };
            out.push(self.script_health(&id)?);
        }
        out.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(out)
    }

    fn latest_version(&self, id: &str) -> Result<u32> {
        let v = self.index.read().map_err(lock_err)?.latest_version(id);
        if v == 0 {
            return Err(Error::NotFound(format!("script {id}")));
        }
        Ok(v)
    }

    fn list_meta(&self) -> Result<Vec<ScriptMeta>> {
        Ok(self.index.read().map_err(lock_err)?.list())
    }

    fn delete_script(&self, id: &str) -> Result<()> {
        crate::common::helpers::validate_id(id)?;
        let lock = self.script_lock(id)?;
        let _guard = lock.lock().map_err(lock_err)?;
        let dir = self.root.join(id);
        if dir.exists() {
            fs::remove_dir_all(&dir)?;
        }
        self.revision.fetch_add(1, Ordering::Relaxed);
        self.drop_live_nodes(id);
        self.index.write().map_err(lock_err)?.remove(id);
        Ok(())
    }

    fn revision(&self) -> u64 {
        self.revision.load(Ordering::Relaxed)
    }

    fn bump_revision(&self) {
        self.revision.fetch_add(1, Ordering::Relaxed);
    }

    fn put_sidecar(&self, id: &str, name: &str, value: &serde_json::Value) -> Result<()> {
        let path = self.sidecar_path(id, name)?;
        if !self.root.join(id).is_dir() {
            return Err(Error::NotFound(format!("script {id}")));
        }
        let data = serde_json::to_vec_pretty(value)?;
        let tmp = path.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
        fs::write(&tmp, data)?;
        fs::rename(&tmp, &path)?;
        Ok(())
    }

    fn get_sidecar(&self, id: &str, name: &str) -> Result<Option<serde_json::Value>> {
        let path = self.sidecar_path(id, name)?;
        if !path.exists() {
            return Ok(None);
        }
        let data = fs::read(path)?;
        Ok(Some(serde_json::from_slice(&data)?))
    }
}
