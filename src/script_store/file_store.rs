use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::sync::{Arc, RwLock};

use serde::{Deserialize, Serialize};

use crate::common::contracts::protocol::LlmRequest;
use crate::common::contracts::script::{MatchKey, Script, ScriptMeta, ScriptNode};
use crate::common::helpers::error::{Error, Result};

use super::config::ScriptStoreConfig;
use super::meta::MetaIndex;
use super::ScriptStore;

/// 存储格式：`<root>/<id>/v<n>.meta.json`（元数据 + request_raw）+ `v<n>.nodes.jsonl`（每行一个节点）。
/// 录制追加节点 = 追加一行 + 重写小 meta，避免长会话整文件重写（写放大 O(1)）。

#[derive(Serialize, Deserialize)]
struct MetaEnvelope {
    meta: ScriptMeta,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    request_raw: Option<LlmRequest>,
}

pub struct FileScriptStore {
    root: PathBuf,
    index: Arc<RwLock<MetaIndex>>,
    revision: Arc<AtomicU64>,
    /// 录制实时合并用的节点缓存（避免每次追加重读整份 nodes.jsonl，长会话 O(N) -> O(1)）。
    live_nodes: Arc<Mutex<HashMap<String, (u32, Vec<ScriptNode>)>>>,
}

const LIVE_CACHE_CAP: usize = 16;

impl FileScriptStore {
    pub fn open(cfg: &ScriptStoreConfig) -> Result<Arc<dyn ScriptStore>> {
        fs::create_dir_all(&cfg.root)?;
        let store = Self {
            root: cfg.root.clone(),
            index: Arc::new(RwLock::new(MetaIndex::default())),
            revision: Arc::new(AtomicU64::new(0)),
            live_nodes: Arc::new(Mutex::new(HashMap::new())),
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

    fn write_meta(&self, meta: &ScriptMeta, request_raw: Option<&LlmRequest>) -> Result<()> {
        let path = self.meta_path(&meta.id, meta.version);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let envelope = MetaEnvelope {
            meta: meta.clone(),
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
    fn write_script(&self, script: &Script, bump: bool) -> Result<()> {
        let mut script = script.clone();
        script.meta.node_count = script.nodes.len();
        self.write_meta(&script.meta, script.request_raw.as_ref())?;
        self.write_nodes(&script.meta.id, script.meta.version, &script.nodes)?;
        if bump {
            self.revision.fetch_add(1, Ordering::Relaxed);
        }
        self.index
            .write()
            .map_err(lock_err)?
            .upsert(script.meta.clone());
        self.drop_live_nodes(&script.meta.id);
        Ok(())
    }
}

fn lock_err<E>(_e: E) -> Error {
    Error::Internal("script store lock poisoned".into())
}

fn key_repr(key: &MatchKey) -> String {
    match key {
        MatchKey::Exact(s) => format!("e:{s}"),
        MatchKey::Prefix(p) => format!("p:{p}"),
        MatchKey::Structured(k) => format!("s:{k:?}"),
    }
}

impl ScriptStore for FileScriptStore {
    fn put_script(&self, script: &Script) -> Result<()> {
        crate::common::helpers::validate_id(&script.meta.id)?;
        self.write_script(script, true)
    }

    /// 录制实时写入：已有剧本时增量追加新节点（O(1) 写放大），
    /// 仅当出现同键替换或剧本不存在时回退整文件写；不递增 revision。
    fn put_script_live(&self, script: &Script) -> Result<()> {
        crate::common::helpers::validate_id(&script.meta.id)?;
        let id = &script.meta.id;
        let mut script = script.clone();
        script.meta.node_count = script.nodes.len();
        let exists = self.latest_version(id).is_ok();
        if !exists {
            self.write_script(&script, false)?;
            self.cache_live_nodes(id, script.meta.version, script.nodes);
            return Ok(());
        }
        let old_nodes = self.old_nodes(id, script.meta.version)?;
        let old_keys: std::collections::HashSet<String> =
            old_nodes.iter().map(|n| key_repr(&n.match_key)).collect();
        let mut replaced = false;
        let fresh: Vec<ScriptNode> = script
            .nodes
            .iter()
            .filter(|n| {
                let kr = key_repr(&n.match_key);
                if old_keys.contains(&kr) {
                    if let Some(o) = old_nodes.iter().find(|o| key_repr(&o.match_key) == kr) {
                        if serde_json::to_vec(o).ok() != serde_json::to_vec(n).ok() {
                            replaced = true;
                        }
                    }
                    false
                } else {
                    true
                }
            })
            .cloned()
            .collect();
        if replaced {
            // 同键内容变化：整文件重写（低频路径）
            self.write_script(&script, false)?;
            self.cache_live_nodes(id, script.meta.version, script.nodes);
            Ok(())
        } else {
            self.append_nodes(id, script.meta.version, &fresh)?;
            self.write_meta(&script.meta, script.request_raw.as_ref())?;
            let version = script.meta.version;
            self.index.write().map_err(lock_err)?.upsert(script.meta);
            let mut merged = old_nodes;
            for node in &fresh {
                merged.push(node.clone());
            }
            self.cache_live_nodes(id, version, merged);
            Ok(())
        }
    }

    fn get_script(&self, id: &str, version: Option<u32>) -> Result<Script> {
        crate::common::helpers::validate_id(id)?;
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
            request_raw: envelope.request_raw,
        })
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
}
