//! Connecting to the service, starting it first if it is not running.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::client::Client;
use crate::endpoint::Endpoint;

const START_TIMEOUT: Duration = Duration::from_secs(3);
const RETRY_EVERY: Duration = Duration::from_millis(100);

#[derive(thiserror::Error, Debug)]
pub enum ConnectError {
    #[error("Could not start the AnyGear service: anygeard was not found.")]
    DaemonNotFound,
    #[error("Could not start the AnyGear service: it did not respond within 3 seconds.")]
    StartTimedOut,
    #[error("Could not start the AnyGear service: {0}")]
    Io(#[from] std::io::Error),
}

/// Connects to the service at `endpoint`. If nothing answers, starts `daemon` and waits for it.
pub async fn connect_or_start(
    endpoint: &Endpoint,
    daemon: Option<PathBuf>,
) -> Result<Client, ConnectError> {
    match Client::connect(endpoint).await {
        Ok(client) => return Ok(client),
        // Starting the service wouldn't help: the name it needs is taken.
        Err(e) if crate::owner::is_not_ours(&e) => return Err(ConnectError::Io(e)),
        Err(_) => {}
    }
    let daemon = daemon.ok_or(ConnectError::DaemonNotFound)?;
    spawn_detached(&daemon)?;

    let deadline = Instant::now() + START_TIMEOUT;
    loop {
        tokio::time::sleep(RETRY_EVERY).await;
        if let Ok(client) = Client::connect(endpoint).await {
            return Ok(client);
        }
        if Instant::now() >= deadline {
            return Err(ConnectError::StartTimedOut);
        }
    }
}

fn daemon_file_name() -> &'static str {
    if cfg!(windows) {
        "anygeard.exe"
    } else {
        "anygeard"
    }
}

/// Looks for `anygeard` next to this program, then on `PATH`.
pub fn find_daemon() -> Option<PathBuf> {
    let name = daemon_file_name();
    let beside = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join(name)));
    if let Some(path) = beside.filter(|p| p.is_file()) {
        return Some(path);
    }
    let path_var = std::env::var_os("PATH")?;
    std::env::split_paths(&path_var)
        .map(|dir| dir.join(name))
        .find(|p| p.is_file())
}

/// Starts the service so that it outlives this program and shows no window.
fn spawn_detached(daemon: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    stop_std_handle_inheritance();

    let mut command = Command::new(daemon);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // Its own process group, so Ctrl+C in this terminal does not stop the service.
        command.process_group(0);
    }

    command.spawn().map(drop)
}

/// Windows children inherit every inheritable handle, including a pipe on this process's standard
/// output. The service would then hold, say, `anygear list | more` open forever, so the caller
/// never sees the output end. Clearing the flag on our own standard handles prevents that; the
/// child still gets the null handles set up above.
#[cfg(windows)]
fn stop_std_handle_inheritance() {
    use windows_sys::Win32::Foundation::{
        SetHandleInformation, HANDLE_FLAG_INHERIT, INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::System::Console::{
        GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
    };
    for which in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
        // SAFETY: GetStdHandle and SetHandleInformation only read and flag this process's own
        // handle table; a null or invalid handle is skipped.
        unsafe {
            let handle = GetStdHandle(which);
            if !handle.is_null() && handle != INVALID_HANDLE_VALUE {
                SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unused_endpoint(test: &str) -> Endpoint {
        Endpoint::for_test(&format!("cli-{test}-{}", std::process::id()))
    }

    /// A program that is always present and exits at once without serving anything.
    fn program_that_exits() -> PathBuf {
        if cfg!(windows) {
            let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
            PathBuf::from(root).join("System32").join("whoami.exe")
        } else if Path::new("/usr/bin/true").is_file() {
            PathBuf::from("/usr/bin/true")
        } else {
            PathBuf::from("/bin/true")
        }
    }

    #[tokio::test]
    async fn missing_daemon_fails_fast() {
        let started = Instant::now();
        let result = connect_or_start(&unused_endpoint("missing"), None).await;
        assert!(matches!(result, Err(ConnectError::DaemonNotFound)));
        assert!(started.elapsed() < Duration::from_secs(1));
    }

    #[tokio::test]
    async fn dead_daemon_times_out() {
        let started = Instant::now();
        let result = connect_or_start(&unused_endpoint("dead"), Some(program_that_exits())).await;
        assert!(matches!(result, Err(ConnectError::StartTimedOut)));
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[tokio::test]
    async fn daemon_path_that_does_not_exist_is_an_error() {
        let missing = PathBuf::from("definitely-not-a-real-anygeard-binary");
        let result = connect_or_start(&unused_endpoint("nopath"), Some(missing)).await;
        assert!(matches!(result, Err(ConnectError::Io(_))));
    }
}
