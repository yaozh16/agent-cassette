//! 请求匹配。

use std::sync::Arc;

use crate::common::contracts::request::NormalizedRequest;
use crate::common::contracts::script::{MatchKey, ScriptNode};

pub mod config;
pub mod exact;
pub mod index;
pub mod max_match;
pub mod prefix;
pub mod structured;
pub mod trie;

pub use config::*;
pub use index::*;

pub trait Matcher: Send + Sync {
    fn select<'a>(
        &self,
        req: &NormalizedRequest,
        nodes: &'a [ScriptNode],
    ) -> Option<&'a ScriptNode>;
}

pub(crate) fn matches_key(req: &NormalizedRequest, key: &MatchKey) -> Option<i32> {
    match key {
        MatchKey::Exact(s) => {
            if req.content_sig == *s {
                Some(1000)
            } else {
                None
            }
        }
        MatchKey::Prefix(p) => {
            if req.content_sig.starts_with(p.as_str()) && !p.is_empty() {
                Some(p.len() as i32)
            } else {
                None
            }
        }
        MatchKey::Structured(k) => {
            let mut score = 0;
            if let Some(model) = &k.model {
                if model != &req.model {
                    return None;
                }
                score += 100;
            }
            if let Some(first_role) = &k.first_role {
                if req.role_seq.first() != Some(first_role) {
                    return None;
                }
                score += 10;
            }
            if let Some(prefix) = &k.prefix {
                if req.content_sig.starts_with(prefix.as_str()) {
                    score += prefix.len() as i32;
                } else {
                    return None;
                }
            }
            Some(score)
        }
    }
}

pub fn create_matcher(cfg: &MatcherConfig) -> Arc<dyn Matcher> {
    match cfg.strategy {
        MatcherStrategy::Exact => Arc::new(exact::ExactMatcher),
        MatcherStrategy::MaxMatch => Arc::new(max_match::MaxMatchMatcher),
        MatcherStrategy::Structured => Arc::new(structured::StructuredMatcher),
        MatcherStrategy::Prefix => Arc::new(prefix::PrefixMatcher),
    }
}
