//! 锁带回放的会话状态、链归属和节点定位。
use super::instance::ReplayEngine;
use crate::common::contracts::request::NormalizedRequest;
use crate::common::contracts::script::Script;
use crate::common::helpers::error::{Error, Result};
use std::sync::Arc;

/// 一条对话链的位置提示：parent 和每个 subagent 各一条。
pub(super) struct ChainPosition {
    /// 该链最近命中的节点（前缀归属判定用）。
    pub(super) last_matched: usize,
    /// 该链下一次尝试的节点位置。
    pub(super) next: usize,
}

/// 锁带会话：per-chain 位置提示集合。
/// 顺序回放 = 1 条；异步 subagent = 每条对话链各一条，互不跳。
pub(super) struct LockedSession {
    pub(super) positions: Vec<ChainPosition>,
    pub(super) last_access_us: u64,
}

/// 锁带匹配结果。
pub(super) struct LockedMatch {
    pub(super) script: Arc<Script>,
    pub(super) node_idx: usize,
    /// cursor / sequential / retry / resync / miss（遥测用）。
    pub(super) tier: &'static str,
    /// 命中的链（首节点索引，遥测用）。
    pub(super) chain_root: usize,
    pub(super) cursor_before: usize,
    pub(super) cursor_after: usize,
}

impl ReplayEngine {
    /// 释放一个锁带回放会话（编排方在发起新 run 前调用，使 instance 名可复用）。
    /// 返回是否存在被释放的会话。幂等：不存在时返回 false。
    ///
    /// 只能显式释放：自动释放（TTL/完成即清）会拆掉耗尽防护（Plan A）——
    /// 该防护依赖已走完的会话持续存在，才能把卡死客户端的循环请求判 miss。
    /// 注入回放轨迹导出器（bootstrap 装配；未注入时回放不直推 actrail）。
    pub fn set_actrail(&self, exporter: crate::recorder::actrail::ActrailExporter) {
        if let Ok(mut slot) = self.actrail.write() {
            *slot = Some(exporter);
        }
    }

    pub fn release_session(&self, tape_id: &str, instance_id: &str) -> bool {
        // IP 掺盐的会话键为 "tape/instance#<ip>"，释放须前缀清扫：
        // 裸键与全部掺盐键一起移除，避免网关重启前同实例名永远无法重置。
        let bare = format!("{}/{}", tape_id, instance_id);
        let salted_prefix = format!("{}/{}#", tape_id, instance_id);
        self.locked_sessions
            .write()
            .map(|mut sessions| {
                let mut released = sessions.remove(&bare).is_some();
                let salted: Vec<String> = sessions
                    .keys()
                    .filter(|k| k.starts_with(&salted_prefix))
                    .cloned()
                    .collect();
                released |= !salted.is_empty();
                for k in salted {
                    sessions.remove(&k);
                }
                released
            })
            .unwrap_or(false)
    }

    pub(super) fn locked_match(
        &self,
        lock: &crate::gateway::router::ReplayLock,
        normalized: &NormalizedRequest,
        now_us: u64,
        client_ip: Option<std::net::IpAddr>,
    ) -> Result<LockedMatch> {
        let script = self.loader.load_latest(&lock.tape_id)?;
        // 游标键掺客户端 IP：并发容器（IP 天然唯一）共用同一实例名时各自获得
        // 独立游标，同一 IP 顺序回放仍复用游标（保留原有语义）。IP 缺失
        // （单元测试/本地直连）退回纯实例键，行为与改动前一致。
        let key = match client_ip {
            Some(ip) => format!("{}/{}#{}", lock.tape_id, lock.instance_id, ip),
            None => format!("{}/{}", lock.tape_id, lock.instance_id),
        };

        let mut sessions = self
            .locked_sessions
            .write()
            .map_err(|_| Error::Internal("locked sessions poisoned".into()))?;
        if sessions.len() > 10_000 {
            sessions.retain(|_, s| now_us.saturating_sub(s.last_access_us) < 600_000_000);
        }
        let session = sessions.entry(key).or_insert(LockedSession {
            positions: vec![ChainPosition {
                last_matched: 0,
                next: 0,
            }],
            last_access_us: now_us,
        });
        session.last_access_us = now_us;

        // Phase 1: try each chain's position (O(chain) per chain, 通常 1-3 条).
        // 链归属（严格）：请求 content_sig 必须以该链 last_matched 的 key 为前缀，
        // 防止 A 链的游标误吞 B 链的请求（磁带内交错时节点索引不区分链）。
        // 链内顺序：归属检查通过后信任游标位置，即使精确内容匹配失败也返回
        // 游标指向的节点。链归属（前缀检查）是门卫，游标驱动序列顺序；
        // 内容漂移（tool 输出含时间戳等易变内容）不会破坏序列推进。
        for pos in session.positions.iter_mut() {
            if !request_belongs_to_chain(&script, pos.last_matched, normalized) {
                continue;
            }
            // sequential 仅对前缀键链有意义：Exact/Structured 键的归属判定
            // 非前缀语义（恒真），未命中应走 Phase 2 内容寻址而不是顺序吞进。
            let allow_sequential = node_is_prefix_keyed(&script.nodes[pos.last_matched]);
            if let Some(m) = locked_step_in_chain(&script, pos, normalized, allow_sequential) {
                return Ok(m);
            }
        }
        // Phase 1b: 链归属（漂移容忍）：内容漂移后，请求不再以 last_matched 的
        // key 为前缀（key 内嵌录制期易变内容，如 ls -la 的时间戳），但链根
        // key（基础提示词）稳定不变，仍可用根前缀判定归属。仅当严格归属无链
        // 认领时启用：非漂移的他链请求已在 Phase 1 被正确链认领，不会误吞。
        // 根归属通过后直接信任游标位置（tier=sequential），无需再试内容匹配：
        // 链结构保证 node[next].key 以 last_matched.key 为前缀，而请求连
        // last_matched.key 前缀都不满足（严格归属已失败）→ 游标/retry 检查
        // 在此数学上不可能命中，直接推进即可，不 fallback 内容搜索死循环。
        for pos in session.positions.iter_mut() {
            if request_belongs_to_chain(&script, pos.last_matched, normalized) {
                continue; // 严格归属可判定的链已在 Phase 1 处理。
            }
            let root = chain_root_of(&script, pos.last_matched);
            if root == pos.last_matched || !request_belongs_to_chain(&script, root, normalized) {
                continue;
            }
            if pos.next < script.nodes.len() {
                let node_idx = pos.next;
                pos.last_matched = node_idx;
                pos.next = next_in_chain(&script, node_idx);
                return Ok(LockedMatch {
                    script: script.clone(),
                    node_idx,
                    tier: "sequential",
                    chain_root: chain_root_of(&script, node_idx),
                    cursor_before: node_idx,
                    cursor_after: pos.next,
                });
            }
        }

        // Phase 2: resync（带内内容寻址）。
        let Some(node_idx) = find_node_in_tape(&script, normalized) else {
            return Ok(LockedMatch {
                script: script.clone(),
                node_idx: usize::MAX,
                tier: "miss",
                chain_root: usize::MAX,
                cursor_before: 0,
                cursor_after: 0,
            });
        };

        // Phase 3: chain 归属（resync 结果是已有链的延续还是新链）。
        // 耗尽防护（Plan A）：磁带走完后客户端继续请求时，阻止已走完链
        // 的重归/从已走完根重建，返回 miss 让客户端收到终止信号后自行停止。
        // 两种循环形态都由这里封死：
        //   卡末节点（4992）：Phase 2 命中末节点 → 归属到已耗尽链 → 被阻止
        //   从头重走（4045）：Phase 2 命中链根 → 从已走完根建新链 → 被阻止
        // 子代理链未走完时其 position 的 next < len，不受影响。
        let miss_on_exhaustion = || {
            Ok(LockedMatch {
                script: script.clone(),
                node_idx: usize::MAX,
                tier: "miss",
                chain_root: usize::MAX,
                cursor_before: 0,
                cursor_after: 0,
            })
        };
        let mut assigned = false;
        for pos in session.positions.iter_mut() {
            if node_continues_chain(&script, node_idx, pos.last_matched) {
                if pos.next >= script.nodes.len() && node_idx <= pos.last_matched {
                    return miss_on_exhaustion();
                }
                pos.last_matched = node_idx;
                pos.next = next_in_chain(&script, node_idx);
                assigned = true;
                break;
            }
        }
        if !assigned {
            let root_already_walked = session.positions.iter().any(|p| {
                chain_root_of(&script, p.last_matched) == node_idx && p.next >= script.nodes.len()
            });
            if root_already_walked {
                return miss_on_exhaustion();
            }
            session.positions.push(ChainPosition {
                last_matched: node_idx,
                next: next_in_chain(&script, node_idx),
            });
            if session.positions.len() > 16 {
                session.positions.remove(0);
            }
        }

        Ok(LockedMatch {
            script: script.clone(),
            node_idx,
            tier: "resync",
            chain_root: chain_root_of(&script, node_idx),
            cursor_before: node_idx,
            cursor_after: node_idx + 1,
        })
    }
}

/// 链内步进：cursor（精确前缀命中）→ retry（同请求幂等）→ sequential
/// （信任游标）。链归属检查由调用方完成；None 表示该链游标已走完。
fn locked_step_in_chain(
    script: &Arc<Script>,
    pos: &mut ChainPosition,
    normalized: &NormalizedRequest,
    allow_sequential: bool,
) -> Option<LockedMatch> {
    if pos.next < script.nodes.len() {
        let node_idx = pos.next;
        if node_prefix_match(&script.nodes[pos.next], normalized) {
            pos.last_matched = node_idx;
            pos.next = next_in_chain(script, node_idx);
            return Some(LockedMatch {
                script: script.clone(),
                node_idx,
                tier: "cursor",
                chain_root: chain_root_of(script, node_idx),
                cursor_before: node_idx,
                cursor_after: pos.next,
            });
        }
    }
    // Retry（必须在 sequential 之前检查）：精确匹配 last_matched
    // （同请求重发返回同一节点，幂等）。前缀匹配会误吞下一轮，只查精确。
    if pos.last_matched < script.nodes.len() {
        if let Some(key) = node_key(&script.nodes[pos.last_matched]) {
            if normalized.content_sig == key {
                return Some(LockedMatch {
                    script: script.clone(),
                    node_idx: pos.last_matched,
                    tier: "retry",
                    chain_root: chain_root_of(script, pos.last_matched),
                    cursor_before: pos.next,
                    cursor_after: pos.next,
                });
            }
        }
    }
    // 链内顺序：归属已通过，游标有效 → 信任游标位置返回该节点，
    // 不 fallback 到内容搜索（避免内容漂移时死循环回 node[0]）。
    if allow_sequential && pos.next < script.nodes.len() {
        let node_idx = pos.next;
        pos.last_matched = node_idx;
        pos.next = next_in_chain(script, node_idx);
        return Some(LockedMatch {
            script: script.clone(),
            node_idx,
            tier: "sequential",
            chain_root: chain_root_of(script, node_idx),
            cursor_before: node_idx,
            cursor_after: pos.next,
        });
    }
    None
}

/// 节点是否持前缀键（sequential 漂移容忍仅对前缀链有意义）。
fn node_is_prefix_keyed(node: &crate::common::contracts::script::ScriptNode) -> bool {
    use crate::common::contracts::script::MatchKey;
    matches!(&node.match_key, MatchKey::Prefix(_))
}

/// 节点 Q 是否延续 last_matched 所在的链（Q 的 key 以 last_matched 的 key 为前缀）。
fn node_continues_chain(script: &Script, node_idx: usize, last_matched: usize) -> bool {
    use crate::common::contracts::script::MatchKey;
    match (
        &script.nodes[node_idx].match_key,
        &script.nodes[last_matched].match_key,
    ) {
        (MatchKey::Prefix(q), MatchKey::Prefix(l)) => q.starts_with(l.as_str()),
        (MatchKey::Exact(q), MatchKey::Exact(l)) => q.starts_with(l.as_str()),
        _ => false,
    }
}

/// 请求是否属于 last_matched 所在的链（请求 content_sig 以该节点 key 为前缀）。
fn request_belongs_to_chain(
    script: &Script,
    last_matched: usize,
    normalized: &NormalizedRequest,
) -> bool {
    use crate::common::contracts::script::MatchKey;
    match &script.nodes[last_matched].match_key {
        MatchKey::Prefix(p) => normalized.content_sig.starts_with(p.as_str()),
        _ => true,
    }
}

/// 节点的 key 值（Prefix / Exact 的字符串）。
fn node_key(node: &crate::common::contracts::script::ScriptNode) -> Option<&str> {
    use crate::common::contracts::script::MatchKey;
    match &node.match_key {
        MatchKey::Prefix(p) => Some(p.as_str()),
        MatchKey::Exact(e) => Some(e.as_str()),
        _ => None,
    }
}

/// 当前节点所在链的下一个节点（跳过磁带内其他链的交错节点）。
fn next_in_chain(script: &Script, current: usize) -> usize {
    let Some(current_key) = node_key(&script.nodes[current]) else {
        return current + 1;
    };
    for i in (current + 1)..script.nodes.len() {
        if let Some(key) = node_key(&script.nodes[i]) {
            if key.starts_with(current_key) {
                return i;
            }
        }
    }
    script.nodes.len()
}

/// 节点所在链的根（沿前缀祖先回溯到最短前缀节点）。
fn chain_root_of(script: &Script, node_idx: usize) -> usize {
    use crate::common::contracts::script::MatchKey;
    let key = match &script.nodes[node_idx].match_key {
        MatchKey::Prefix(p) => p.clone(),
        _ => return node_idx,
    };
    let mut best_root = node_idx;
    let mut best_len = key.len();
    for (i, node) in script.nodes.iter().enumerate() {
        if i == node_idx {
            continue;
        }
        if let MatchKey::Prefix(p) = &node.match_key {
            if p.len() < best_len && key.starts_with(p.as_str()) {
                best_root = i;
                best_len = p.len();
            }
        }
    }
    best_root
}

fn node_prefix_match(
    node: &crate::common::contracts::script::ScriptNode,
    normalized: &NormalizedRequest,
) -> bool {
    use crate::common::contracts::script::MatchKey;
    match &node.match_key {
        MatchKey::Prefix(p) => normalized.content_sig.starts_with(p.as_str()),
        MatchKey::Exact(e) => &normalized.content_sig == e,
        MatchKey::Structured(s) => {
            s.model.as_deref() == Some(normalized.model.as_str()) || s.model.is_none()
        }
    }
}

fn find_node_in_tape(script: &Script, normalized: &NormalizedRequest) -> Option<usize> {
    use crate::common::contracts::script::MatchKey;
    let mut best: Option<(usize, usize)> = None;
    for (i, node) in script.nodes.iter().enumerate() {
        let matched = match &node.match_key {
            MatchKey::Prefix(p) => normalized.content_sig.starts_with(p.as_str()),
            MatchKey::Exact(e) => &normalized.content_sig == e,
            MatchKey::Structured(_) => false,
        };
        if matched {
            let len = match &node.match_key {
                MatchKey::Prefix(p) => p.len(),
                MatchKey::Exact(e) => e.len(),
                _ => 0,
            };
            match best {
                Some((best_len, _)) if best_len >= len => {}
                _ => best = Some((len, i)),
            }
        }
    }
    best.map(|(_, i)| i)
}
