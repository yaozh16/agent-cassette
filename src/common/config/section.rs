//! Section 注册表：config 与 section 路径的唯一映射点（装配 / 生成 / UI 消费）。

/// 一个配置文件 section 的描述：路径 + 由 JsonSchema 生成的 schema。
pub struct SectionSpec {
    pub path: &'static str,
    pub schema: fn() -> schemars::Schema,
    /// 配置组用途说明（来自各 config 的 Config::summary）。
    pub summary: &'static str,
    /// 配置示例（来自各 config 的 Config::example，多行 TOML 片段）。
    pub example: &'static str,
}

impl SectionSpec {
    pub const fn new(
        path: &'static str,
        schema: fn() -> schemars::Schema,
        summary: &'static str,
        example: &'static str,
    ) -> Self {
        Self {
            path,
            schema,
            summary,
            example,
        }
    }
}
