//! 后台守护：父子进程分离（父进程等待就绪后退出，子进程 setsid 常驻）。
//!
//! 子进程由父进程以 `--daemon-child` 重新 exec 自身，stdout/stderr 重定向到日志文件；
//! PID 文件由父进程写入，子进程退出后由 stop 幂等清理。

use std::io::Read;
use std::net::SocketAddr;
use std::path::Path;
#[cfg(unix)]
use std::process::{Command, Stdio};
use std::time::Duration;
#[cfg(unix)]
use std::time::Instant;

use crate::common::helpers::error::{Error, Result};

#[cfg(unix)]
use super::lock::{acquire_launch_lock, instance_locked, launch_locked};
#[cfg(unix)]
use super::readiness::{clear_readiness, read_readiness};

const START_TIMEOUT: Duration = Duration::from_secs(15);
const STOP_TIMEOUT: Duration = Duration::from_secs(10);
const POLL_INTERVAL: Duration = Duration::from_millis(100);

/// 后台启动：以 `child_args` 重新 exec 自身为守护子进程，等待子进程发布实际端点后返回。
#[cfg(unix)]
pub fn start(child_args: &[String], pid_file: &Path, log_file: &Path) -> Result<()> {
    use std::os::unix::process::CommandExt;

    let _launch_lock = acquire_launch_lock(pid_file)?;
    if instance_locked(pid_file)? || legacy_instance_running(pid_file)? {
        let pid = read_pid(pid_file)?.map_or_else(|| "unknown".to_string(), |pid| pid.to_string());
        return Err(Error::Invalid(format!(
            "already running (pid {pid}, pidfile {})",
            pid_file.display()
        )));
    }
    let _ = std::fs::remove_file(pid_file);
    clear_readiness(pid_file)?;

    ensure_parent_dir(log_file)?;
    ensure_parent_dir(pid_file)?;
    let log = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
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

    let deadline = Instant::now() + START_TIMEOUT;
    loop {
        if let Some(status) = child.try_wait()? {
            let _ = std::fs::remove_file(pid_file);
            let _ = clear_readiness(pid_file);
            return Err(Error::Invalid(format!(
                "daemon exited during startup ({status}); log tail:\n{}",
                log_tail(log_file, 20)
            )));
        }
        if let Some(endpoints) = read_readiness(pid_file)? {
            if !endpoints.is_empty() && endpoints.iter().all(|endpoint| endpoint_ready(endpoint)) {
                tracing::info!(
                    pid,
                    pidfile = %pid_file.display(),
                    log = %log_file.display(),
                    "started in background"
                );
                for endpoint in endpoints {
                    println!("URL: {endpoint}");
                }
                return Ok(());
            }
        }
        if Instant::now() >= deadline {
            let _ = std::fs::remove_file(pid_file);
            let _ = clear_readiness(pid_file);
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
pub fn start(_child_args: &[String], _pid_file: &Path, _log_file: &Path) -> Result<()> {
    Err(Error::Unsupported(
        "daemon mode (-d) is only supported on unix".into(),
    ))
}

/// 停止后台实例：SIGTERM 后等待退出，并清理 PID 文件（幂等）。
#[cfg(unix)]
pub fn stop(pid_file: &Path) -> Result<()> {
    let locked = instance_locked(pid_file)?;
    let legacy = !locked && legacy_instance_running(pid_file)?;
    if !locked && !legacy {
        let _ = std::fs::remove_file(pid_file);
        clear_readiness(pid_file)?;
        tracing::info!(pidfile = %pid_file.display(), "no running instance");
        return Ok(());
    }
    let pid = read_pid(pid_file)?.ok_or_else(|| {
        Error::Invalid(format!(
            "running daemon has no pidfile at {}",
            pid_file.display()
        ))
    })?;
    unsafe {
        libc::kill(pid as libc::pid_t, libc::SIGTERM);
    }
    let deadline = Instant::now() + STOP_TIMEOUT;
    while Instant::now() < deadline {
        let running = if legacy {
            process_alive(pid)
        } else {
            instance_locked(pid_file)?
        };
        if !running {
            let _ = std::fs::remove_file(pid_file);
            clear_readiness(pid_file)?;
            tracing::info!(pid, "stopped");
            return Ok(());
        }
        std::thread::sleep(POLL_INTERVAL);
    }
    Err(Error::Invalid(format!(
        "process {pid} did not stop within {}s",
        STOP_TIMEOUT.as_secs()
    )))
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
    if instance_locked(pid_file)? || legacy_instance_running(pid_file)? {
        let pid = read_pid(pid_file)?.map_or_else(|| "unknown".to_string(), |pid| pid.to_string());
        println!("running (pid {pid})");
        if let Some(endpoints) = read_readiness(pid_file)? {
            for endpoint in endpoints {
                println!("URL: {endpoint}");
            }
        }
        return Ok(true);
    }
    if launch_locked(pid_file)? {
        println!("starting (pidfile {})", pid_file.display());
        return Ok(true);
    }
    let stale_pid = read_pid(pid_file)?;
    let _ = std::fs::remove_file(pid_file);
    clear_readiness(pid_file)?;
    match stale_pid {
        Some(pid) => println!("not running (stale pidfile pid {pid} removed)"),
        None => println!("not running (no pidfile at {})", pid_file.display()),
    }
    Ok(false)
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

#[cfg(unix)]
fn read_pid(pid_file: &Path) -> Result<Option<u32>> {
    let raw = match std::fs::read_to_string(pid_file) {
        Ok(raw) => raw,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let trimmed = raw.trim();
    let pid = if trimmed.starts_with('{') {
        serde_json::from_str::<serde_json::Value>(trimmed)?
            .get("pid")
            .and_then(serde_json::Value::as_u64)
            .and_then(|pid| u32::try_from(pid).ok())
            .ok_or_else(|| {
                Error::Invalid(format!("invalid pidfile content: {}", pid_file.display()))
            })?
    } else {
        trimmed.parse::<u32>().map_err(|_| {
            Error::Invalid(format!("invalid pidfile content: {}", pid_file.display()))
        })?
    };
    Ok(Some(pid))
}

#[cfg(unix)]
fn managed_pidfile(pid_file: &Path) -> Result<bool> {
    match std::fs::read_to_string(pid_file) {
        Ok(raw) => Ok(raw.trim_start().starts_with('{')),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error.into()),
    }
}

#[cfg(unix)]
fn process_alive(pid: u32) -> bool {
    unsafe {
        if libc::kill(pid as libc::pid_t, 0) == 0 {
            return true;
        }
        std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
    }
}

#[cfg(unix)]
fn legacy_instance_running(pid_file: &Path) -> Result<bool> {
    if managed_pidfile(pid_file)? || read_readiness(pid_file)?.is_some() {
        return Ok(false);
    }
    Ok(read_pid(pid_file)?.is_some_and(process_alive))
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

fn endpoint_ready(endpoint: &str) -> bool {
    let addr = endpoint
        .strip_prefix("http://")
        .or_else(|| endpoint.strip_prefix("https://"))
        .unwrap_or(endpoint)
        .split('/')
        .next()
        .unwrap_or_default();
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
