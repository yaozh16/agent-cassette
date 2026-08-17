use crate::common::contracts::request::NormalizedRequest;
use crate::common::contracts::script::ScriptNode;

use super::{matches_key, Matcher};

/// 前缀模糊匹配：请求内容以匹配键前缀开头。
pub struct PrefixMatcher;

impl Matcher for PrefixMatcher {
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
