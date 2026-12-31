//! 剪贴板同步控制 IPC：供 `hspinput-settings.exe` 的「同步」页读写局域网设备列表、配对与设备名。
//!
//! Windows 使用仅本用户 + 当前会话可访问的命名管道 `\\.\pipe\hspinput-clipctl-<SID>-<session>`，
//! 协议为单行 JSON 请求 → 单行 JSON 响应。

use std::sync::{Arc, Mutex, PoisonError};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PeerInfo {
    pub id: String,
    pub name: String,
    pub status: String,
    pub last_seen: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NearbyInfo {
    pub id: String,
    pub name: String,
    pub model: String,
    pub address: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CtlSnapshot {
    pub running: bool,
    pub device_name: String,
    pub pairing_code: Option<String>,
    pub pair_status: String,
    pub peers: Vec<PeerInfo>,
    pub nearby: Vec<NearbyInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum CtlCommand {
    GetState,
    SetWatching { watching: bool },
    BeginPairing,
    CancelPairing,
    JoinPairing { address: String, code: String },
    Unpair { device_id: String },
    Refresh,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CtlResponse {
    pub ok: bool,
    pub error: Option<String>,
    pub state: CtlSnapshot,
}

/// 跨线程共享的快照与命令队列；由主线程 `ClipboardApp::wake` 排空并更新快照。
#[derive(Clone)]
pub struct CtlBridge {
    snapshot: Arc<Mutex<CtlSnapshot>>,
    tx: std::sync::mpsc::Sender<CtlCommand>,
}

impl CtlBridge {
    pub fn new(
        snapshot: Arc<Mutex<CtlSnapshot>>,
        tx: std::sync::mpsc::Sender<CtlCommand>,
    ) -> Self {
        Self { snapshot, tx }
    }

    pub fn publish(&self, state: CtlSnapshot) {
        *self.snapshot.lock().unwrap_or_else(PoisonError::into_inner) = state;
    }

    #[cfg(windows)]
    pub fn dispatch(&self, cmd: CtlCommand, waker: &bamboo_slip::Waker) -> CtlResponse {
        let is_read = matches!(cmd, CtlCommand::GetState);
        if !is_read {
            let _ = self.tx.send(cmd);
            waker.wake();
            // 给主线程短暂时间处理配对码生成 / 状态更新
            std::thread::sleep(std::time::Duration::from_millis(60));
        }
        let state = self
            .snapshot
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        CtlResponse {
            ok: true,
            error: None,
            state,
        }
    }
}

#[cfg(windows)]
pub fn spawn(bridge: CtlBridge, waker: bamboo_slip::Waker) {
    let _ = std::thread::Builder::new()
        .name("hspinput-clipctl".to_owned())
        .spawn(move || serve_loop(bridge, waker));
}

#[cfg(not(windows))]
pub fn spawn(_bridge: CtlBridge, _waker: bamboo_slip::Waker) {}

#[cfg(windows)]
fn serve_loop(bridge: CtlBridge, waker: bamboo_slip::Waker) {
    use std::io::{BufRead, BufReader, Write};
    use std::os::windows::io::FromRawHandle;

    use windows::Win32::Foundation::{CloseHandle, LocalFree, HLOCAL};
    use windows::Win32::Security::Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorW;
    use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
    use windows::Win32::Storage::FileSystem::PIPE_ACCESS_DUPLEX;
    use windows::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
        PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
    };
    use windows::core::{HSTRING, PCWSTR};

    let Ok(pipe_name) = pipe_name() else {
        tracing::warn!("clipctl: failed to compute pipe name");
        return;
    };
    let sddl = current_user_sddl().unwrap_or_default();
    let name_w = HSTRING::from(&pipe_name);
    let sddl_w = (!sddl.is_empty()).then(|| HSTRING::from(&sddl));

    loop {
        let mut sd = PSECURITY_DESCRIPTOR::default();
        let mut sa = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            ..Default::default()
        };
        let sa_ptr = if let Some(s) = &sddl_w {
            let ok = unsafe {
                ConvertStringSecurityDescriptorToSecurityDescriptorW(
                    PCWSTR(s.as_ptr()),
                    1,
                    &mut sd,
                    None,
                )
            };
            if ok.is_ok() {
                sa.lpSecurityDescriptor = sd.0;
                Some(&sa as *const SECURITY_ATTRIBUTES)
            } else {
                None
            }
        } else {
            None
        };
        let handle = unsafe {
            CreateNamedPipeW(
                PCWSTR(name_w.as_ptr()),
                PIPE_ACCESS_DUPLEX,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                PIPE_UNLIMITED_INSTANCES,
                64 * 1024,
                64 * 1024,
                0,
                sa_ptr,
            )
        };
        if !sd.0.is_null() {
            unsafe {
                let _ = LocalFree(Some(HLOCAL(sd.0)));
            }
        }
        if handle.is_invalid() {
            std::thread::sleep(std::time::Duration::from_millis(250));
            continue;
        }
        let connected = unsafe { ConnectNamedPipe(handle, None) }.is_ok()
            || std::io::Error::last_os_error().raw_os_error() == Some(535);
        if connected {
            let mut file = unsafe { std::fs::File::from_raw_handle(handle.0) };
            let mut line = String::new();
            let mut reader = BufReader::new(&mut file);
            if reader.read_line(&mut line).is_ok() && !line.trim().is_empty() {
                let resp = match serde_json::from_str::<CtlCommand>(line.trim()) {
                    Ok(cmd) => bridge.dispatch(cmd, &waker),
                    Err(error) => CtlResponse {
                        ok: false,
                        error: Some(error.to_string()),
                        state: CtlSnapshot::default(),
                    },
                };
                if let Ok(mut json) = serde_json::to_vec(&resp) {
                    json.push(b'\n');
                    let file_mut = reader.get_mut();
                    let _ = file_mut.write_all(&json);
                    let _ = file_mut.flush();
                }
            }
            let raw = std::os::windows::io::IntoRawHandle::into_raw_handle(reader.into_inner());
            let h = windows::Win32::Foundation::HANDLE(raw);
            let _ = unsafe { DisconnectNamedPipe(h) };
            let _ = unsafe { CloseHandle(h) };
        } else {
            let _ = unsafe { CloseHandle(handle) };
        }
    }
}

#[cfg(windows)]
fn current_user_sid() -> Option<String> {
    use windows::Win32::Foundation::{CloseHandle, LocalFree, HANDLE, HLOCAL};
    use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
    use windows::Win32::Security::{GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER};
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    use windows::core::PWSTR;

    let mut token = HANDLE::default();
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }.ok()?;
    let mut len = 0u32;
    let _ = unsafe { GetTokenInformation(token, TokenUser, None, 0, &mut len) };
    if len == 0 {
        let _ = unsafe { CloseHandle(token) };
        return None;
    }
    let mut buf = vec![0u8; len as usize];
    let ok = unsafe {
        GetTokenInformation(
            token,
            TokenUser,
            Some(buf.as_mut_ptr().cast()),
            len,
            &mut len,
        )
    };
    let _ = unsafe { CloseHandle(token) };
    if ok.is_err() {
        return None;
    }
    let user = unsafe { &*(buf.as_ptr() as *const TOKEN_USER) };
    let mut str_ptr = PWSTR::null();
    if unsafe { ConvertSidToStringSidW(user.User.Sid, &mut str_ptr) }.is_err() || str_ptr.is_null() {
        return None;
    }
    let s = unsafe { str_ptr.to_string() }.ok();
    let _ = unsafe { LocalFree(Some(HLOCAL(str_ptr.0.cast()))) };
    s
}

#[cfg(windows)]
fn pipe_name() -> std::io::Result<String> {
    use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
    use windows::Win32::System::Threading::GetCurrentProcessId;

    let sid = current_user_sid().unwrap_or_else(|| "user".to_owned());
    let mut session = 0u32;
    unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &mut session) }
        .map_err(std::io::Error::other)?;
    Ok(format!(r"\\.\pipe\hspinput-clipctl-{sid}-{session}"))
}

#[cfg(windows)]
fn current_user_sddl() -> Option<String> {
    let sid = current_user_sid()?;
    Some(format!("O:{sid}D:(A;;GA;;;{sid})"))
}
