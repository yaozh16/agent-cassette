//! 后台守护：父子进程分离（父进程等待就绪后退出，子进程 setsid 常驻）。
//!
//! 子进程由父进程以 `--daemon-child` 重新 exec 自身，stdout/stderr 重定向到日志文件；
//! PID 文件由父进程写入，子进程退出后由 stop 幂等清理。

use std::io::Read;
use std::net::SocketAddr;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::common::helpers::error::{Error, Result};

const START_TIMEOUT: Duration = Duration::from_secs(15);
const STOP_TIMEOUT: Duration = Duration::from_secs(10);
const POLL_INTERVAL: Duration = Duration::from_millis(100);

/// 后台启动：以 `child_args` 重新 exec 自身为守护子进程，等待全部监听地址就绪后返回。
/// `check_addrs` 为需要 TCP 可达的监听地址（二进制自行提供，如 gateway / web 监听地址）。
#[cfg(unix)]
pub fn start(
    child_args: &[String],
    pid_file: &Path,
    log_file: &Path,
    check_addrs: &[String],
) -> Result<()> {
    use std::os::unix::process::CommandExt;

    if let Some(pid) = read_pid(pid_file)? {
        if process_alive(pid) {
            return Err(Error::Invalid(format!(
                "already running (pid {pid}, pidfile {})",
                pid_file.display()
            )));
        }
        let _ = std::fs::remove_file(pid_file);
    }

    ensure_parent_dir(log_file)?;
    ensure_parent_dir(pid_file)?;
    let log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_file)?;

    let mut cmd = Command::new(std::env::current_exe()?);
    cmd.args(child_args)
        .stdin(Stdio::null())
        .stdout(Stdio::from(log.try_clone()?))
        .stderr(Stdio::from(log));
    // 新会话：脱离控制终端，终端关闭/信号不影响后台进程。
    unsafe {
        cmd.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    let mut child = cmd.spawn().map_err(|e| {
        Error::Invalid(format!(
            "cannot spawn daemon child: {e} (log: {})",
            log_file.display()
        ))
    })?;
    let pid = child.id();
    std::fs::write(pid_file, pid.to_string())?;

    let deadline = Instant::now() + START_TIMEOUT;
    loop {
        if let Some(status) = child.try_wait()? {
            let _ = std::fs::remove_file(pid_file);
            return Err(Error::Invalid(format!(
                "daemon exited during startup ({status}); log tail:\n{}",
                log_tail(log_file, 20)
            )));
        }
        if check_addrs.iter().all(|addr| tcp_ready(addr)) {
            tracing::info!(
                pid,
                pidfile = %pid_file.display(),
                log = %log_file.display(),
                "started in background"
            );
            return Ok(());
        }
        if Instant::now() >= deadline {
            let _ = std::fs::remove_file(pid_file);
            return Err(Error::Invalid(format!(
                "daemon did not become ready within {}s; log tail:\n{}",
                START_TIMEOUT.as_secs(),
                log_tail(log_file, 20)
            )));
        }
        std::thread::sleep(POLL_INTERVAL);
    }
}

#[cfg(not(unix))]
pub fn start(
    _child_args: &[String],
    _pid_file: &Path,
    _log_file: &Path,
    _check_addrs: &[String],
) -> Result<()> {
    Err(Error::Unsupported(
        "daemon mode (-d) is only supported on unix".into(),
    ))
}

/// 停止后台实例：SIGTERM 后等待退出，并清理 PID 文件（幂等）。
#[cfg(unix)]
pub fn stop(pid_file: &Path) -> Result<()> {
    match read_pid(pid_file)? {
        None => {
            tracing::info!(pidfile = %pid_file.display(), "no running instance");
            Ok(())
        }
        Some(pid) => {
            if !process_alive(pid) {
                let _ = std::fs::remove_file(pid_file);
                tracing::info!(pid, "stale pidfile removed (process not running)");
                return Ok(());
            }
            unsafe {
                libc::kill(pid as libc::pid_t, libc::SIGTERM);
            }
            let deadline = Instant::now() + STOP_TIMEOUT;
            while process_alive(pid) && Instant::now() < deadline {
                std::thread::sleep(POLL_INTERVAL);
            }
            if process_alive(pid) {
                return Err(Error::Invalid(format!(
                    "process {pid} did not stop within {}s",
                    STOP_TIMEOUT.as_secs()
                )));
            }
            let _ = std::fs::remove_file(pid_file);
            tracing::info!(pid, "stopped");
            Ok(())
        }
    }
}

#[cfg(not(unix))]
pub fn stop(_pid_file: &Path) -> Result<()> {
    Err(Error::Unsupported(
        "daemon stop is only supported on unix".into(),
    ))
}

/// 查询后台实例运行状态；返回是否在运行。
#[cfg(unix)]
pub fn status(pid_file: &Path) -> Result<bool> {
    match read_pid(pid_file)? {
        None => {
            println!("not running (no pidfile at {})", pid_file.display());
            Ok(false)
        }
        Some(pid) if process_alive(pid) => {
            println!("running (pid {pid})");
            Ok(true)
        }
        Some(pid) => {
            let _ = std::fs::remove_file(pid_file);
            println!("not running (stale pidfile pid {pid})");
            Ok(false)
        }
    }
}

#[cfg(not(unix))]
pub fn status(_pid_file: &Path) -> Result<bool> {
    Err(Error::Unsupported(
        "daemon status is only supported on unix".into(),
    ))
}

fn ensure_parent_dir(path: &Path) -> Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    Ok(())
}

fn read_pid(pid_file: &Path) -> Result<Option<u32>> {
    let raw = match std::fs::read_to_string(pid_file) {
        Ok(raw) => raw,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let pid = raw
        .trim()
        .parse::<u32>()
        .map_err(|_| Error::Invalid(format!("invalid pidfile content: {}", pid_file.display())))?;
    Ok(Some(pid))
}

fn process_alive(pid: u32) -> bool {
    unsafe {
        if libc::kill(pid as libc::pid_t, 0) == 0 {
            return true;
        }
        std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
    }
}

fn log_tail(log_file: &Path, lines: usize) -> String {
    let mut f = match std::fs::File::open(log_file) {
        Ok(f) => f,
        Err(_) => return String::new(),
    };
    let mut buf = Vec::new();
    if f.read_to_end(&mut buf).is_err() {
        return String::new();
    }
    let text = String::from_utf8_lossy(&buf);
    text.lines()
        .rev()
        .take(lines)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect::<Vec<_>>()
        .join("\n")
}

fn tcp_ready(addr: &str) -> bool {
    let Some(socket) = to_connect_addr(addr) else {
        return false;
    };
    std::net::TcpStream::connect_timeout(&socket, Duration::from_millis(300)).is_ok()
}

/// 监听地址 → 可连接地址：`0.0.0.0` / `::` 换为回环地址。
fn to_connect_addr(addr: &str) -> Option<SocketAddr> {
    let trimmed = addr.trim();
    if let Some(rest) = trimmed.strip_prefix('[') {
        let close = rest.find(']')?;
        let host = &rest[..close];
        let port: u16 = rest.get(close + 2..)?.parse().ok()?;
        let host = if host == "::" || host.is_empty() {
            "::1"
        } else {
            host
        };
        return format!("[{host}]:{port}").parse().ok();
    }
    let (host, port) = trimmed.rsplit_once(':')?;
    let port: u16 = port.parse().ok()?;
    let host = if host.is_empty() || host == "0.0.0.0" || host == "::" {
        "127.0.0.1"
    } else {
        host
    };
    format!("{host}:{port}").parse().ok()
}
