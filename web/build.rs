//! 在 Cargo 构建 Web 包时同步生成控制台和 Markdown 静态帮助。
use std::{env, path::PathBuf, process::Command};

fn main() {
    let web = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("Cargo package directory"));

    // 文档生成器递归读取本地链接，引用的文档、图片和脚本也属于构建输入。
    for input in [
        "../docs",
        "../assets",
        "../scripts",
        "../README.md",
        "../README.zh-CN.md",
        "../AGENTS.md",
        "ui/src",
        "ui/help",
        "ui/index.html",
        "ui/package.json",
        "ui/package-lock.json",
        "ui/vite.config.js",
    ] {
        println!("cargo:rerun-if-changed={}", web.join(input).display());
    }

    // 只运行现有本地依赖，不调用 install、ci 或 npx。
    let status = Command::new("npm")
        .args(["--offline", "run", "build"])
        .current_dir(web.join("ui"))
        .status()
        .expect("Web build requires locally installed Node.js and npm");
    assert!(
        status.success(),
        "Web asset build failed; inspect the build output and local frontend dependencies"
    );
}
