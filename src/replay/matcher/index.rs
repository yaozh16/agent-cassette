use std::collections::HashMap;
use std::sync::Arc;

use crate::common::contracts::request::NormalizedRequest;
use crate::common::contracts::script::{MatchKey, Script, ScriptNode, StructuredKey};

use super::config::MatcherStrategy;
use super::trie::PrefixTrie;

/// 剧本节点索引：exact 走哈希表、prefix 走 Trie、structured 走小规模线性表。
/// exact/prefix 匹配复杂度与节点数解耦（禁止线性扫描）。
pub struct NodeIndex {
    exact: HashMap<String, usize>,
    prefix: PrefixTrie<usize>,
    structured: Vec<(StructuredKey, usize)>,
}

/// 跨剧本全局匹配索引：一次查找即定位剧本与节点，匹配开销与剧本数解耦。
pub struct GlobalIndex {
    exact: HashMap<String, (String, usize)>,
    prefix: PrefixTrie<(String, usize)>,
    structured: Vec<(StructuredKey, String, usize)>,
}

impl GlobalIndex {
    pub fn build(scripts: &[(String, Arc<Script>)]) -> Self {
        let mut exact = HashMap::new();
        let mut prefix = PrefixTrie::new();
        let mut structured = Vec::new();
        for (id, script) in scripts {
            for (i, node) in script.nodes.iter().enumerate() {
                match &node.match_key {
                    MatchKey::Exact(s) => {
                        exact.insert(s.clone(), (id.clone(), i));
                    }
                    MatchKey::Prefix(p) => {
                        prefix.insert(p, (id.clone(), i));
                    }
                    MatchKey::Structured(k) => {
                        structured.push((k.clone(), id.clone(), i));
                    }
                }
            }
        }
        Self {
            exact,
            prefix,
            structured,
        }
    }

    pub fn find(
        &self,
        req: &NormalizedRequest,
        strategy: MatcherStrategy,
    ) -> Option<(String, usize)> {
        match strategy {
            MatcherStrategy::Exact => self.exact.get(&req.content_sig).cloned(),
            MatcherStrategy::Prefix => self.prefix.longest_match(&req.content_sig),
            MatcherStrategy::MaxMatch => self
                .exact
                .get(&req.content_sig)
                .cloned()
                .or_else(|| self.prefix.longest_match(&req.content_sig))
                .or_else(|| self.best_structured(req)),
            MatcherStrategy::Structured => self.best_structured(req),
        }
    }

    /// 就地插入一个剧本节点（录制追加节点时使用，避免全局重建）。
    pub fn insert(&mut self, script_id: &str, node_idx: usize, key: &MatchKey) {
        match key {
            MatchKey::Exact(s) => {
                self.exact
                    .insert(s.clone(), (script_id.to_string(), node_idx));
            }
            MatchKey::Prefix(p) => {
                self.prefix.insert(p, (script_id.to_string(), node_idx));
            }
            MatchKey::Structured(k) => {
                self.structured
                    .push((k.clone(), script_id.to_string(), node_idx));
            }
        }
    }

    fn best_structured(&self, req: &NormalizedRequest) -> Option<(String, usize)> {
        let mut best: Option<(i32, (String, usize))> = None;
        for (key, id, idx) in &self.structured {
            if let Some(score) = structured_score(req, key) {
                if best.as_ref().map(|(s, _)| score > *s).unwrap_or(true) {
                    best = Some((score, (id.clone(), *idx)));
                }
            }
        }
        best.map(|(_, hit)| hit)
    }
}

impl NodeIndex {
    pub fn build(nodes: &[ScriptNode]) -> Self {
        let mut exact = HashMap::new();
        let mut prefix = PrefixTrie::new();
        let mut structured = Vec::new();
        for (i, node) in nodes.iter().enumerate() {
            match &node.match_key {
                MatchKey::Exact(s) => {
                    exact.insert(s.clone(), i);
                }
                MatchKey::Prefix(p) => {
                    prefix.insert(p, i);
                }
                MatchKey::Structured(k) => {
                    structured.push((k.clone(), i));
                }
            }
        }
        Self {
            exact,
            prefix,
            structured,
        }
    }

    pub fn find(&self, req: &NormalizedRequest, strategy: MatcherStrategy) -> Option<usize> {
        match strategy {
            MatcherStrategy::Exact => self.exact.get(&req.content_sig).copied(),
            MatcherStrategy::Prefix => self.prefix.longest_match(&req.content_sig),
            MatcherStrategy::MaxMatch => self
                .exact
                .get(&req.content_sig)
                .copied()
                .or_else(|| self.prefix.longest_match(&req.content_sig))
                .or_else(|| self.best_structured(req)),
            MatcherStrategy::Structured => self.best_structured(req),
        }
    }

    fn best_structured(&self, req: &NormalizedRequest) -> Option<usize> {
        let mut best: Option<(i32, usize)> = None;
        for (key, idx) in &self.structured {
            if let Some(score) = structured_score(req, key) {
                if best.map(|(s, _)| score > s).unwrap_or(true) {
                    best = Some((score, *idx));
                }
            }
        }
        best.map(|(_, idx)| idx)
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
