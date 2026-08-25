use std::collections::HashMap;

struct TrieNode<V> {
    children: HashMap<u8, TrieNode<V>>,
    /// 以当前节点结尾的前缀对应的值列表（同一前缀可多候选）。
    values: Vec<V>,
}

impl<V> Default for TrieNode<V> {
    fn default() -> Self {
        Self {
            children: HashMap::new(),
            values: Vec::new(),
        }
    }
}

impl<V> Drop for TrieNode<V> {
    /// 链式结构深度可达前缀长度（如 100K token），递归 Drop 会栈溢出，改为迭代式。
    fn drop(&mut self) {
        let mut stack: Vec<TrieNode<V>> = self.children.drain().map(|(_, node)| node).collect();
        while let Some(mut node) = stack.pop() {
            stack.extend(node.children.drain().map(|(_, child)| child));
        }
    }
}

/// 前缀 Trie：对 Prefix 型匹配键建立索引，匹配开销 O(prefix_len)，避免按节点线性扫描。
pub struct PrefixTrie<V> {
    root: TrieNode<V>,
}

impl<V: Clone> PrefixTrie<V> {
    pub fn new() -> Self {
        Self {
            root: TrieNode::default(),
        }
    }

    pub fn insert(&mut self, prefix: &str, value: V) {
        let mut node = &mut self.root;
        for &b in prefix.as_bytes() {
            node = node.children.entry(b).or_default();
        }
        node.values.push(value);
    }

    /// 返回恰好挂在指定前缀上的可变值列表，不执行最长前缀回退。
    pub fn values_mut(&mut self, prefix: &str) -> Option<&mut Vec<V>> {
        let mut node = &mut self.root;
        for &byte in prefix.as_bytes() {
            node = node.children.get_mut(&byte)?;
        }
        (!node.values.is_empty()).then_some(&mut node.values)
    }

    /// 返回内容匹配到的最长前缀对应的值列表（同一前缀可多值）。
    pub fn longest_match(&self, content: &str) -> Option<&[V]> {
        let mut node = &self.root;
        let mut best = None;
        for &b in content.as_bytes() {
            match node.children.get(&b) {
                Some(next) => {
                    node = next;
                    if !node.values.is_empty() {
                        best = Some(node.values.as_slice());
                    }
                }
                None => break,
            }
        }
        best
    }
}
