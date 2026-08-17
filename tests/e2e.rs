//! 容器级真实端到端回归测试入口（真实进程 / 真实端口，禁止任何 Mock）。
//!
//! 用例按主题拆分：`tests/cases/<case_name>.rs`；共享工具在 `tests/common/`。

mod cases;
mod common;
