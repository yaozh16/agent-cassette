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
        let state = dir.join("control-state.json");
        let raw = base_toml(
            port,
            scripts.to_str().unwrap(),
            telemetry.to_str().unwrap(),
            "direct",
            state.to_str().unwrap(),
        );
        let raw = format!(
            "[operation_directory]\nroot = {:?}\n{raw}",
            dir.to_str().unwrap()
        );
        let parsed = parse_config(&raw);
        write_test_upstream_catalog(dir, &parsed);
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
            "start",
            "--daemon",
            "--config",
            cfg.to_str().unwrap(),
            "--pid-file",
            pid_arg,
            "--log-file",
            log_arg,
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
        let pid_file_value: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&pid_file).unwrap()).unwrap();
        let pid = pid_file_value["pid"].as_u64().unwrap();
        assert!(pid > 0);

        let out = run(&["status", "--pid-file", pid_arg]);
        assert!(out.status.success());
        assert!(String::from_utf8_lossy(&out.stdout).contains("running"));

        // 重复 -d 应报 already running
        let out = run(&[
            "start",
            "--daemon",
            "--config",
            cfg.to_str().unwrap(),
            "--pid-file",
            pid_arg,
            "--log-file",
            log_arg,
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

    /// 真实进程重启：运行期控制面变更经 ControlState 保留，删除的组不复活。
    #[tokio::test]
    async fn daemon_restart_preserves_control_state() {
        let work = temp_dir("daemon-state");
        let port = free_port();
        let cfg = write_config(&work, port);
        let pid_file = work.join("agent-cassette.pid");
        let log_file = work.join("agent-cassette.log");
        let pid_arg = pid_file.to_str().unwrap();
        let log_arg = log_file.to_str().unwrap();
        let state_file = work.join("control-state.json");
        let base = format!("http://127.0.0.1:{port}");
        let client = reqwest::Client::new();

        let start = || {
            run(&[
                "start",
                "--daemon",
                "--config",
                cfg.to_str().unwrap(),
                "--pid-file",
                pid_arg,
                "--log-file",
                log_arg,
            ])
        };
        let stop = || run(&["stop", "--pid-file", pid_arg]);

        // 第一轮：启动 → 建组 / 改组策略 / 改治理 → 停止
        let out = start();
        assert!(
            out.status.success(),
            "daemon start failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let guard = DaemonGuard {
            pid_file: pid_file.clone(),
        };
        wait_ready(&base).await;
        let resp = client
            .post(format!("{base}/internal/groups"))
            .json(&serde_json::json!({"id": "g1"}))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), 201);
        let resp = client
            .put(format!("{base}/internal/groups/g1/policy"))
            .json(&serde_json::json!({
                "mode": "replay", "seed": 7,
                "shaping": {"mode": "direct", "direct": {"ttft_ms": 1, "tpot_ms": 1}},
                "fault": {}, "proxy": {}
            }))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), 204);
        let resp = client
            .put(format!("{base}/internal/governance"))
            .json(&serde_json::json!({"enabled": true, "rate_per_sec": 5, "burst": 10}))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), 204);
        // 首启种子 + 运行期变更已落盘
        let v: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&state_file).unwrap()).unwrap();
        assert_eq!(v["groups"]["g1"]["policy"]["seed"], 7);
        assert_eq!(v["governance"]["rate_per_sec"], 5);
        let out = stop();
        assert!(out.status.success(), "stop failed");
        wait_closed(port).await;

        // 第二轮：重启 → 组 / 策略 / 治理保留
        let out = start();
        assert!(out.status.success(), "restart failed");
        wait_ready(&base).await;
        let resp = client
            .get(format!("{base}/internal/groups"))
            .send()
            .await
            .unwrap();
        let groups: serde_json::Value = resp.json().await.unwrap();
        assert!(
            groups.as_array().unwrap().iter().any(|g| g["id"] == "g1"),
            "重启后组 g1 应保留"
        );
        let resp = client
            .get(format!("{base}/internal/groups/g1/policy"))
            .send()
            .await
            .unwrap();
        let policy: serde_json::Value = resp.json().await.unwrap();
        assert_eq!(policy["seed"], 7, "重启后组策略应保留");
        let resp = client
            .get(format!("{base}/internal/governance"))
            .send()
            .await
            .unwrap();
        let gov: serde_json::Value = resp.json().await.unwrap();
        assert_eq!(gov["rate_per_sec"], 5, "重启后治理配置应保留");

        // 第三轮：删除组 → 重启 → 不复活（快照语义）
        let resp = client
            .delete(format!("{base}/internal/groups/g1"))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), 204);
        let out = stop();
        assert!(out.status.success());
        wait_closed(port).await;
        let out = start();
        assert!(out.status.success());
        wait_ready(&base).await;
        let resp = client
            .get(format!("{base}/internal/groups"))
            .send()
            .await
            .unwrap();
        let groups: serde_json::Value = resp.json().await.unwrap();
        assert!(
            !groups.as_array().unwrap().iter().any(|g| g["id"] == "g1"),
            "删除的组不应在重启后复活"
        );
        let out = stop();
        assert!(out.status.success());
        wait_closed(port).await;
        drop(guard);
    }

    /// 损坏的 state 文件不应阻止启动：坏文件被备份、回落 config 种子。
    #[tokio::test]
    async fn daemon_start_survives_corrupted_state() {
        let work = temp_dir("daemon-corrupt");
        let port = free_port();
        let cfg = write_config(&work, port);
        let pid_file = work.join("agent-cassette.pid");
        let log_file = work.join("agent-cassette.log");
        let pid_arg = pid_file.to_str().unwrap();
        let state_file = work.join("control-state.json");
        std::fs::write(&state_file, "{not valid json").unwrap();

        let out = run(&[
            "start",
            "--daemon",
            "--config",
            cfg.to_str().unwrap(),
            "--pid-file",
            pid_arg,
            "--log-file",
            log_file.to_str().unwrap(),
        ]);
        assert!(
            out.status.success(),
            "损坏 state 不应阻止启动: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let guard = DaemonGuard {
            pid_file: pid_file.clone(),
        };
        wait_ready(&format!("http://127.0.0.1:{port}")).await;
        let corrupts = std::fs::read_dir(&work)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains("corrupt"))
            .count();
        assert!(corrupts >= 1, "坏文件应被备份为 *.corrupt.*");
        let out = run(&["stop", "--pid-file", pid_arg]);
        assert!(out.status.success());
        wait_closed(port).await;
        drop(guard);
    }
}
