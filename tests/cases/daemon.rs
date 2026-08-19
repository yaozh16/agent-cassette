//! `-d` 后台启动 / `status` / `stop` 的容器级真实进程回归测试（真实二进制 / 真实端口）。

#[cfg(unix)]
mod unix_daemon {
    use std::path::{Path, PathBuf};
    use std::process::{Command, Output};
    use std::time::{Duration, Instant};

    use crate::common::*;

    fn bin() -> &'static str {
        env!("CARGO_BIN_EXE_agent-cassette")
    }

    fn run(args: &[&str]) -> Output {
        Command::new(bin()).args(args).output().unwrap()
    }

    fn write_config(dir: &Path, port: u16) -> PathBuf {
        let scripts = dir.join("scripts");
        let telemetry = dir.join("telemetry.ndjson");
        let raw = base_toml(
            port,
            scripts.to_str().unwrap(),
            telemetry.to_str().unwrap(),
            "direct",
        );
        let cfg = dir.join("config.toml");
        std::fs::write(&cfg, raw).unwrap();
        cfg
    }

    fn tcp_open(port: u16) -> bool {
        std::net::TcpStream::connect(("127.0.0.1", port)).is_ok()
    }

    async fn wait_closed(port: u16) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            if !tcp_open(port) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("port {port} still open after stop");
    }

    /// 测试结束（含 panic）时确保后台实例被停止，避免孤儿进程。
    struct DaemonGuard {
        pid_file: PathBuf,
    }

    impl Drop for DaemonGuard {
        fn drop(&mut self) {
            let _ = run(&["stop", "--pid-file", self.pid_file.to_str().unwrap()]);
        }
    }

    #[tokio::test]
    async fn daemon_start_status_stop_roundtrip() {
        let work = temp_dir("daemon");
        let port = free_port();
        let cfg = write_config(&work, port);
        let pid_file = work.join("agent-cassette.pid");
        let log_file = work.join("agent-cassette.log");
        let pid_arg = pid_file.to_str().unwrap();
        let log_arg = log_file.to_str().unwrap();

        // 未启动时 stop / status 幂等
        let out = run(&["stop", "--pid-file", pid_arg]);
        assert!(out.status.success());
        let out = run(&["status", "--pid-file", pid_arg]);
        assert!(out.status.success());
        assert!(String::from_utf8_lossy(&out.stdout).contains("not running"));

        // -d 后台启动
        let out = run(&[
            "-d",
            "--pid-file",
            pid_arg,
            "--log-file",
            log_arg,
            cfg.to_str().unwrap(),
        ]);
        assert!(
            out.status.success(),
            "daemon start failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let guard = DaemonGuard {
            pid_file: pid_file.clone(),
        };

        let base = format!("http://127.0.0.1:{port}");
        wait_ready(&base).await;
        let pid: u32 = std::fs::read_to_string(&pid_file)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        assert!(pid > 0);

        let out = run(&["status", "--pid-file", pid_arg]);
        assert!(out.status.success());
        assert!(String::from_utf8_lossy(&out.stdout).contains("running"));

        // 重复 -d 应报 already running
        let out = run(&[
            "-d",
            "--pid-file",
            pid_arg,
            "--log-file",
            log_arg,
            cfg.to_str().unwrap(),
        ]);
        assert!(!out.status.success());

        // stop 后端口关闭、pidfile 清理
        let out = run(&["stop", "--pid-file", pid_arg]);
        assert!(
            out.status.success(),
            "stop failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        wait_closed(port).await;
        assert!(!pid_file.exists(), "pidfile should be removed after stop");

        let out = run(&["status", "--pid-file", pid_arg]);
        assert!(out.status.success());
        assert!(String::from_utf8_lossy(&out.stdout).contains("not running"));
        drop(guard);
    }
}
