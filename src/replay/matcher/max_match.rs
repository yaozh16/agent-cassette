use crate::common::contracts::request::NormalizedRequest;
use crate::common::contracts::script::ScriptNode;

use super::{matches_key, Matcher};

/// 最大匹配：在全部节点中选择得分最高（匹配最长前缀 / 最多字段）的节点。
pub struct MaxMatchMatcher;

impl Matcher for MaxMatchMatcher {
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
