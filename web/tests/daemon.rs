//! `agent-cassette-web` 的 `-d` 后台启动 / `status` / `stop` 回归测试（真实二进制 / 真实端口）。

#[cfg(unix)]
mod unix_daemon {
    use std::path::{Path, PathBuf};
    use std::process::{Command, Output};
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

    fn bin() -> &'static str {
        env!("CARGO_BIN_EXE_agent-cassette-web")
    }

    fn run(args: &[&str]) -> Output {
        Command::new(bin()).args(args).output().unwrap()
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "agent-cassette-web-e2e-{tag}-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn free_port() -> u16 {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.local_addr().unwrap().port()
    }

    fn tcp_open(port: u16) -> bool {
        std::net::TcpStream::connect(("127.0.0.1", port)).is_ok()
    }

    fn wait_tcp(port: u16) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            if tcp_open(port) {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        panic!("web did not become ready on port {port}");
    }

    fn wait_closed(port: u16) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            if !tcp_open(port) {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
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
    async fn web_daemon_start_status_stop_roundtrip() {
        let work = temp_dir("daemon");
        let port = free_port();
        let pid_file = work.join("agent-cassette-web.pid");
        let log_file = work.join("agent-cassette-web.log");
        let dist = Path::new(env!("CARGO_MANIFEST_DIR")).join("dist");
        let pid_arg = pid_file.to_str().unwrap();
        let log_arg = log_file.to_str().unwrap();
        let listen = format!("127.0.0.1:{port}");

        // 未启动时 stop / status 幂等
        let out = run(&["stop", "--pid-file", pid_arg]);
        assert!(out.status.success());
        let out = run(&["status", "--pid-file", pid_arg]);
        assert!(out.status.success());
        assert!(String::from_utf8_lossy(&out.stdout).contains("not running"));

        // -d 后台启动
        let out = run(&[
            "-d",
            "--listen",
            &listen,
            "--api",
            "http://127.0.0.1:9",
            "--dist",
            dist.to_str().unwrap(),
            "--pid-file",
            pid_arg,
            "--log-file",
            log_arg,
        ]);
        assert!(
            out.status.success(),
            "web daemon start failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let guard = DaemonGuard {
            pid_file: pid_file.clone(),
        };

        wait_tcp(port);
        let client = reqwest::Client::new();
        let base = format!("http://127.0.0.1:{port}");
        let resp = client.get(format!("{base}/healthz")).send().await.unwrap();
        assert_eq!(resp.status(), 200);
        // 静态 UI 可访问且非空
        let resp = client.get(format!("{base}/")).send().await.unwrap();
        assert_eq!(resp.status(), 200);
        assert!(!resp.text().await.unwrap().is_empty());

        let pid: u32 = std::fs::read_to_string(&pid_file)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        assert!(pid > 0);
        let out = run(&["status", "--pid-file", pid_arg]);
        assert!(out.status.success());
        assert!(String::from_utf8_lossy(&out.stdout).contains("running"));

        // stop 后端口关闭、pidfile 清理
        let out = run(&["stop", "--pid-file", pid_arg]);
        assert!(
            out.status.success(),
            "stop failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        wait_closed(port);
        assert!(!pid_file.exists(), "pidfile should be removed after stop");

        let out = run(&["status", "--pid-file", pid_arg]);
        assert!(out.status.success());
        assert!(String::from_utf8_lossy(&out.stdout).contains("not running"));
        drop(guard);
    }
}
