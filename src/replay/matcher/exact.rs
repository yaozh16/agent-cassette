use crate::common::contracts::request::NormalizedRequest;
use crate::common::contracts::script::ScriptNode;

use super::{matches_key, Matcher};

/// 严格匹配：仅接受 Exact 匹配键且内容完全一致。
pub struct ExactMatcher;

impl Matcher for ExactMatcher {
    fn select<'a>(
        &self,
        req: &NormalizedRequest,
        nodes: &'a [ScriptNode],
    ) -> Option<&'a ScriptNode> {
        nodes
            .iter()
            .find(|n| matches_key(req, &n.match_key).is_some())
    }
}
