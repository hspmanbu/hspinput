//! 第 3 层语音同音纠错条的临时低级键盘钩子（方案 B）：
//! 仅在语音纠错条可见期间安装，支持按数字键 `1`–`5` 直接选中替换、`Esc` 收起，
//! 敲任意其他物理键（非纯修饰键）立即放行并收起纠错条；收起或销毁时自动卸载，零常驻开销。

use std::cell::RefCell;

use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_CONTROL, VK_ESCAPE, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU,
    VK_NUMPAD1, VK_NUMPAD5, VK_RCONTROL, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, HC_ACTION, HHOOK, KBDLLHOOKSTRUCT, LLKHF_INJECTED, SetWindowsHookExW,
    UnhookWindowsHookEx, WH_KEYBOARD_LL, WM_KEYDOWN, WM_SYSKEYDOWN,
};

use crate::dispatch::StatusEvent;
use crate::ui::StatusEvents;

struct HookState {
    count: usize,
    on_status: StatusEvents,
}

thread_local! {
    static HOOK_STATE: RefCell<Option<HookState>> = const { RefCell::new(None) };
}

/// UI 线程 RAII 语音纠错条数字键拦截钩子。
pub(in crate::ui) struct CorrectionKeyHook {
    hook: HHOOK,
}

impl CorrectionKeyHook {
    pub(in crate::ui) fn install(count: usize, on_status: StatusEvents) -> Option<Self> {
        if count == 0 {
            return None;
        }
        HOOK_STATE.with(|slot| {
            *slot.borrow_mut() = Some(HookState { count, on_status });
        });
        let hook = unsafe {
            SetWindowsHookExW(
                WH_KEYBOARD_LL,
                Some(correction_kbd_proc),
                Some(crate::ui::module_handle()),
                0,
            )
        };
        match hook {
            Ok(hook) => Some(Self { hook }),
            Err(error) => {
                HOOK_STATE.with(|slot| *slot.borrow_mut() = None);
                tracing::warn!(%error, "voice correction keyboard hook install failed");
                None
            }
        }
    }
}

impl Drop for CorrectionKeyHook {
    fn drop(&mut self) {
        HOOK_STATE.with(|slot| *slot.borrow_mut() = None);
        let _ = unsafe { UnhookWindowsHookEx(self.hook) };
    }
}

fn is_modifier_vk(vk: u16) -> bool {
    matches!(
        vk,
        x if x == VK_SHIFT.0
            || x == VK_LSHIFT.0
            || x == VK_RSHIFT.0
            || x == VK_CONTROL.0
            || x == VK_LCONTROL.0
            || x == VK_RCONTROL.0
            || x == VK_MENU.0
            || x == VK_LMENU.0
            || x == VK_RMENU.0
            || x == VK_LWIN.0
            || x == VK_RWIN.0
    )
}

fn has_ctrl_alt_win_down() -> bool {
    unsafe {
        (GetAsyncKeyState(i32::from(VK_CONTROL.0)) as u16 & 0x8000) != 0
            || (GetAsyncKeyState(i32::from(VK_MENU.0)) as u16 & 0x8000) != 0
            || (GetAsyncKeyState(i32::from(VK_LWIN.0)) as u16 & 0x8000) != 0
            || (GetAsyncKeyState(i32::from(VK_RWIN.0)) as u16 & 0x8000) != 0
    }
}

fn digit_index(vk: u16) -> Option<usize> {
    if (0x31..=0x35).contains(&vk) {
        Some((vk - 0x31) as usize)
    } else if (VK_NUMPAD1.0..=VK_NUMPAD5.0).contains(&vk) {
        Some((vk - VK_NUMPAD1.0) as usize)
    } else {
        None
    }
}

unsafe extern "system" fn correction_kbd_proc(
    code: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if code == HC_ACTION as i32
        && matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN)
        && let Some(info) = unsafe { (lparam.0 as *const KBDLLHOOKSTRUCT).as_ref() }
        && (info.flags.0 & LLKHF_INJECTED.0) == 0
    {
        let vk = info.vkCode as u16;
        if !is_modifier_vk(vk) {
            let decision = HOOK_STATE.with(|slot| {
                let state = slot.borrow();
                let state = state.as_ref()?;
                if vk == VK_ESCAPE.0 {
                    (state.on_status)(StatusEvent::VoiceDismissCorrections);
                    return Some(true);
                }
                if !has_ctrl_alt_win_down()
                    && let Some(idx) = digit_index(vk)
                    && idx < state.count
                {
                    (state.on_status)(StatusEvent::VoicePickCorrection(idx));
                    return Some(true);
                }
                (state.on_status)(StatusEvent::VoiceDismissCorrections);
                Some(false)
            });
            if decision == Some(true) {
                return LRESULT(1);
            }
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}
