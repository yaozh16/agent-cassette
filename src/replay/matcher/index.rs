use std::collections::HashMap;
use std::sync::Arc;

use crate::common::contracts::request::NormalizedRequest;
use crate::common::contracts::script::{MatchKey, Script, StructuredKey};

use super::trie::PrefixTrie;

/// 同 key 跨剧本候选：created_at_us 与 weight 来自剧本元数据 / 节点，
/// 供选择策略做稳定排序（created_at_us, script_id）与加权选择。
#[derive(Debug, Clone)]
pub struct Candidate {
    pub created_at_us: u64,
    pub script_id: String,
    pub node_idx: usize,
    pub weight: f32,
}

/// 跨剧本匹配索引：match_key → 候选列表（同 key 多剧本并存，不再隐式覆盖）。
pub struct GlobalIndex {
    exact: HashMap<String, Vec<Candidate>>,
    prefix: PrefixTrie<Candidate>,
    structured: Vec<(StructuredKey, Vec<Candidate>)>,
}

impl GlobalIndex {
    pub fn build(scripts: &[(String, Arc<Script>)]) -> Self {
        let mut index = Self {
            exact: HashMap::new(),
            prefix: PrefixTrie::new(),
            structured: Vec::new(),
        };
        for (id, script) in scripts {
            for (i, node) in script.nodes.iter().enumerate() {
                index.insert(
                    id,
                    script.meta.created_at_us,
                    i,
                    node.weight,
                    &node.match_key,
                );
            }
        }
        index
    }

    /// 节点自身决定匹配语义；冲突时按 exact、最长 prefix、structured 依次定位 key 等价类。
    pub fn candidates(&self, req: &NormalizedRequest) -> Vec<Candidate> {
        let mut out = if let Some(candidates) = self.exact.get(&req.content_sig) {
            candidates.clone()
        } else if let Some(candidates) = self.prefix.longest_match(&req.content_sig) {
            candidates.to_vec()
        } else {
            self.best_structured(req)
        };
        // 稳定排序：created_at_us 升序，script_id 字典序为次级（选择策略依赖该顺序可复现）。
        out.sort_by(|a, b| {
            (a.created_at_us, a.script_id.as_str()).cmp(&(b.created_at_us, b.script_id.as_str()))
        });
        out
    }

    /// 就地插入一个候选（录制追加节点时使用，避免全局重建）。
    pub fn insert(
        &mut self,
        script_id: &str,
        created_at_us: u64,
        node_idx: usize,
        weight: f32,
        key: &MatchKey,
    ) {
        let cand = Candidate {
            created_at_us,
            script_id: script_id.to_string(),
            node_idx,
            weight,
        };
        match key {
            MatchKey::Exact(s) => upsert_candidate(self.exact.entry(s.clone()).or_default(), cand),
            MatchKey::Prefix(p) => {
                if let Some(candidates) = self.prefix.values_mut(p) {
                    upsert_candidate(candidates, cand);
                } else {
                    self.prefix.insert(p, cand);
                }
            }
            MatchKey::Structured(k) => {
                if let Some((_, candidates)) = self
                    .structured
                    .iter_mut()
                    .find(|(candidate_key, _)| candidate_key == k)
                {
                    upsert_candidate(candidates, cand);
                } else {
                    self.structured.push((k.clone(), vec![cand]));
                }
            }
        }
    }

    /// 录制热更新：同步当前剧本的全部 key；同 key / 同剧本候选就地更新，新 key 追加。
    /// 新 session 的首个节点也通过这里进入已构建的全局索引。
    pub fn upsert_nodes(&mut self, script: &Script) {
        let id = &script.meta.id;
        for (node_idx, node) in script.nodes.iter().enumerate() {
            self.insert(
                id,
                script.meta.created_at_us,
                node_idx,
                node.weight,
                &node.match_key,
            );
        }
    }

    fn best_structured(&self, req: &NormalizedRequest) -> Vec<Candidate> {
        let mut best: Option<i32> = None;
        let mut out: Vec<Candidate> = Vec::new();
        for (key, candidates) in &self.structured {
            if let Some(score) = structured_score(req, key) {
                match best {
                    Some(s) if score > s => {
                        best = Some(score);
                        out = candidates.clone();
                    }
                    // 不同 structured key 即使得分相同，也不是同一个候选等价类。
                    // 保持既有的稳定首胜语义，select 仅作用于胜出 key 的跨剧本候选。
                    Some(s) if score == s => {}
                    Some(_) => {}
                    None => {
                        best = Some(score);
                        out = candidates.clone();
                    }
                }
            }
        }
        out
    }
}

fn upsert_candidate(candidates: &mut Vec<Candidate>, incoming: Candidate) {
    if let Some(candidate) = candidates
        .iter_mut()
        .find(|candidate| candidate.script_id == incoming.script_id)
    {
        *candidate = incoming;
    } else {
        candidates.push(incoming);
    }
}

fn structured_score(req: &NormalizedRequest, key: &StructuredKey) -> Option<i32> {
    let mut score = 0;
    if let Some(model) = &key.model {
        if model != &req.model {
            return None;
        }
        score += 100;
    }
    if let Some(first_role) = &key.first_role {
        if req.role_seq.first() != Some(first_role) {
            return None;
        }
        score += 10;
    }
    if let Some(prefix) = &key.prefix {
        if req.content_sig.starts_with(prefix.as_str()) {
            score += prefix.len() as i32;
        } else {
            return None;
        }
    }
    Some(score)
}
