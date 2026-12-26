//! 起服务前把自己提到 root。
//!
//! `ryst serve` 要绑 23/telnet，`ryst servchat` 要开 7201–7204，还要读写
//! `/etc/ryst`。这些都不是普通用户能干的，所以两个命令在非 root 下会先
//! `sudo` 重新执行自己，而不是让用户去背 `sudo ryst serve`。
//!
//! 三个必须有的性质：
//!
//! 1. **不套娃**：子进程带着 [`GUARD`] 环境变量回来，看到就不再提权。
//! 2. **stdin 留给 sudo**：`Command` 默认继承 stdio，所以密码提示能落到终端上。
//! 3. **能逃**：`--no-elevate` 直接跳过（CI、systemd 已经是 root、故意跑高位端口）。
//!
//! 这里只用 `/proc/self` 判 root，不引 `libc`：`proc(5)` 规定该目录的所有者是
//! 进程的 effective UID。

use std::io::IsTerminal;
use std::process::{Command, ExitCode};

/// 提权后置位；子进程看到它就不再提权。
pub const GUARD: &str = "RYST_ELEVATED";

/// [`elevate`] 的三种结局。
pub enum Elevation {
    /// 本来就是 root，或已经是被 `sudo` 拉起来的子进程。
    NotNeeded,
    /// `sudo` 跑完了，退出码要原样透传给外面。
    Done(ExitCode),
    /// `sudo` 都没能起来（不在 PATH、无权限）。
    Failed(String),
}

/// 当前进程的 effective UID 是不是 0。
pub fn is_root() -> bool {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata("/proc/self")
        .map(|meta| meta.uid() == 0)
        .unwrap_or(false)
}

/// 这次启动会不会真的去 `sudo`（用来先打一行提示）。
pub fn will_elevate() -> bool {
    !is_root() && std::env::var_os(GUARD).is_none()
}

/// 非 root 时用 `sudo` 重新执行自己（参数原样带上）。
pub fn elevate() -> Elevation {
    if is_root() || std::env::var_os(GUARD).is_some() {
        return Elevation::NotNeeded;
    }
    // 没有终端就不去碰 `sudo`：它会挂在密码提示上，把 CI 和 nohup 一起拖死。
    if !std::io::stdin().is_terminal() && !std::io::stderr().is_terminal() {
        return Elevation::Failed(
            "没有终端可以输入 sudo 密码；请先在终端里运行，或加 --no-elevate".to_owned(),
        );
    }
    let exe = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(error) => return Elevation::Failed(error.to_string()),
    };
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    let status = Command::new("sudo")
        // sudo 默认清环境，`RYST_ELEVATED` 必须显式带过去，否则子进程会再提一次。
        .arg(format!("--preserve-env={GUARD}"))
        .arg("--")
        .arg(&exe)
        .args(&args)
        .env(GUARD, "1")
        .status();
    match status {
        Ok(status) => Elevation::Done(match status.code() {
            Some(code) => ExitCode::from(u8::try_from(code).unwrap_or(1)),
            None => ExitCode::FAILURE,
        }),
        Err(error) => Elevation::Failed(error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// root 下不提权；这里同时覆盖“CI 里本来就不是 root”的情况——
    /// 判据只有一条：**不该在已经是 root 时再 sudo 一次**。
    #[test]
    fn root_never_reexecs() {
        if !is_root() {
            return;
        }
        assert!(matches!(elevate(), Elevation::NotNeeded));
    }
}
