//! 「同步」页的剪贴板局域网设备管理逻辑（命名管道 IPC，方案 A）。

use super::Settings;
use crate::jobs::clip_sync_ctl::{self, ClipCtlCommand};

impl Settings {
    pub(super) fn refresh_clip_sync(&mut self, watch: bool) {
        let cmd = if watch {
            ClipCtlCommand::SetWatching { watching: true }
        } else {
            ClipCtlCommand::GetState
        };
        match clip_sync_ctl::send(&cmd) {
            Ok(snapshot) => {
                self.clip_sync = snapshot;
                self.clip_sync_error = None;
            }
            Err(err) => {
                self.clip_sync_error = Some(err);
            }
        }
    }

    pub(super) fn run_clip_sync_cmd(&mut self, cmd: ClipCtlCommand) {
        match clip_sync_ctl::send(&cmd) {
            Ok(snapshot) => {
                self.clip_sync = snapshot;
                self.clip_sync_error = None;
            }
            Err(err) => {
                self.clip_sync_error = Some(err);
            }
        }
    }
}
