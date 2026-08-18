# 编码原则
**模块与目录映射**：模块路径必须与目录结构一一对应（{A}_{B}_{C}.rs Bad {A}/{B}/{C}.rs Good），每个目录必须有 mod.rs 承载自身逻辑，单文件超过 500 行或单目录超过 7 个文件时强制拆分。

**分层与导出**：分层隔离，对外仅暴露接口/抽象（隐藏具体实现），通过依赖倒置实现内部可插拔替换；公共逻辑抽至 common/ 或 shared/。mod.rs 和 lib.rs 仅作为声明和导出入口（mod + pub use），禁止编写业务逻辑实现，实现代码必须放在独立子文件中。

**构造模式**：对于同一抽象的不同实现，推荐使用interface abstract class + config结构体 + factory的模式，隐藏内部实现路径

**谨慎export**: 严禁不必要export

# 配置
**不做配置扁平化**：上层 config 只嵌入子模块 config 结构体，不做字段扁平化。每个子模块的配置封装在自己的 config.rs 里，上层只组装但不感知内部字段。


# 测试
- 不写模块层级以下的单元测试；测试最小单元是 container 功能
- 只写**禁止任何Mock**的**使用流程的真实端到端回归测试**
- 如果一个测试会因为字段常量修改、打印日志修改而失效，就不要写。

# 编译
尽量使用`cargo build --release`编译

**禁止cargo check**



# 提交规范
提交commit需添加 `Co-Authored-By:` 协作署名（按实际协作者填写，不限定模型），并按照规范表明fix/refactor/feat/doc/test/等
- 提交前注意执行`cargo fmt`
- commit message 使用英文，按 bullet style 保存关键信息，而不是太多细节。
