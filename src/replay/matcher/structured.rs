use crate::common::contracts::request::NormalizedRequest;
use crate::common::contracts::script::ScriptNode;

use super::{matches_key, Matcher};

/// 结构化匹配：按模型 / 首角色 / 前缀组合字段匹配。
pub struct StructuredMatcher;

impl Matcher for StructuredMatcher {
    fn select<'a>(
        &self,
        req: &NormalizedRequest,
        nodes: &'a [ScriptNode],
    ) -> Option<&'a ScriptNode> {
        nodes
            .iter()
            .filter_map(|n| matches_key(req, &n.match_key).map(|score| (score, n)))
            .max_by_key(|(score, _)| *score)
            .map(|(_, n)| n)
    }
}
