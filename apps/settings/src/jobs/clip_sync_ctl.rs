//! 与 `hspinput-clipboard.exe` 通信的本用户命名管道客户端（方案 A）。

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
pub struct ClipCtlSnapshot {
    pub running: bool,
    pub device_name: String,
    pub pairing_code: Option<String>,
    pub pair_status: String,
    pub peers: Vec<PeerInfo>,
    pub nearby: Vec<NearbyInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum ClipCtlCommand {
    GetState,
    SetWatching { watching: bool },
    BeginPairing,
    CancelPairing,
    JoinPairing { address: String, code: String },
    Unpair { device_id: String },
    Refresh,
}

#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClipCtlResponse {
    pub ok: bool,
    pub error: Option<String>,
    pub state: ClipCtlSnapshot,
}

#[cfg(windows)]
pub fn send(cmd: &ClipCtlCommand) -> Result<ClipCtlSnapshot, String> {
    use std::io::{BufRead, BufReader, Write};

    let pipe = pipe_name().map_err(|e| e.to_string())?;
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&pipe)
        .map_err(|e| format!("无法连接剪贴板服务（请先启用剪贴板）：{e}"))?;
    let mut line = serde_json::to_vec(cmd).map_err(|e| e.to_string())?;
    line.push(b'\n');
    file.write_all(&line).map_err(|e| e.to_string())?;
    file.flush().map_err(|e| e.to_string())?;
    let mut buf = String::new();
    let mut reader = BufReader::new(file);
    reader.read_line(&mut buf).map_err(|e| e.to_string())?;
    let resp: ClipCtlResponse =
        serde_json::from_str(buf.trim()).map_err(|e| format!("响应解析失败：{e}"))?;
    if resp.ok {
        Ok(resp.state)
    } else {
        Err(resp.error.unwrap_or_else(|| "操作失败".to_owned()))
    }
}

#[cfg(not(windows))]
pub fn send(_cmd: &ClipCtlCommand) -> Result<ClipCtlSnapshot, String> {
    Err("仅 Windows 设置页通过命名管道管理剪贴板同步".to_owned())
}

#[cfg(windows)]
fn pipe_name() -> std::io::Result<String> {
    use windows::Win32::Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree};
    use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
    use windows::Win32::Security::{GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser};
    use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
    use windows::Win32::System::Threading::{
        GetCurrentProcess, GetCurrentProcessId, OpenProcessToken,
    };
    use windows::core::PWSTR;

    let sid = (|| -> Option<String> {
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
        if unsafe { ConvertSidToStringSidW(user.User.Sid, &mut str_ptr) }.is_err()
            || str_ptr.is_null()
        {
            return None;
        }
        let s = unsafe { str_ptr.to_string() }.ok();
        let _ = unsafe { LocalFree(Some(HLOCAL(str_ptr.0.cast()))) };
        s
    })()
    .unwrap_or_else(|| "user".to_owned());

    let mut session = 0u32;
    unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &mut session) }
        .map_err(std::io::Error::other)?;
    Ok(format!(r"\\.\pipe\hspinput-clipctl-{sid}-{session}"))
}
