//! 低级全局键盘钩子（仅观察不拦截）：让 2D 打字小猫在中文、英文、未组句与连续敲空格等所有场景下
//! 都能即时拍爪并弹出对应的按键气泡。仅在小猫样式且窗口可见时安装，隐藏/切换样式/退出时立即摘除。

use std::cell::Cell;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    VK_ADD, VK_BACK, VK_CAPITAL, VK_CONTROL, VK_DECIMAL, VK_DELETE, VK_DIVIDE, VK_DOWN, VK_END,
    VK_ESCAPE, VK_F1, VK_F12, VK_HOME, VK_INSERT, VK_LCONTROL, VK_LEFT, VK_LMENU, VK_LSHIFT,
    VK_LWIN, VK_MENU, VK_MULTIPLY, VK_NEXT, VK_NUMPAD0, VK_NUMPAD9, VK_OEM_1, VK_OEM_2, VK_OEM_3,
    VK_OEM_4, VK_OEM_5, VK_OEM_6, VK_OEM_7, VK_OEM_COMMA, VK_OEM_MINUS, VK_OEM_PERIOD, VK_OEM_PLUS,
    VK_PRIOR, VK_RCONTROL, VK_RETURN, VK_RIGHT, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT, VK_SPACE,
    VK_SUBTRACT, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, HC_ACTION, HHOOK, KBDLLHOOKSTRUCT, LLKHF_INJECTED, PostMessageW,
    SetWindowsHookExW, UnhookWindowsHookEx, WH_KEYBOARD_LL, WM_APP, WM_KEYDOWN, WM_SYSKEYDOWN,
};

/// 钩子投递给状态条窗口的按键通知消息（`WPARAM` 为虚拟键码 `vk`）。
/// 避开 `WM_APP`（`WM_WAKE`）、`WM_APP + 1`（候选右键菜单）、`WM_APP + 2`（面板外点击关闭）。
pub(in crate::ui) const WM_CAT_VK: u32 = WM_APP + 3;

thread_local! {
    static TARGET_HWND: Cell<isize> = const { Cell::new(0) };
}

/// UI 线程 RAII 键盘观察钩子。
pub(in crate::ui::status) struct CatKeyHook {
    hook: HHOOK,
}

impl CatKeyHook {
    pub(in crate::ui::status) fn install(hwnd: HWND) -> Option<Self> {
        TARGET_HWND.with(|slot| slot.set(hwnd.0 as isize));
        let hook = unsafe {
            SetWindowsHookExW(
                WH_KEYBOARD_LL,
                Some(kbd_proc),
                Some(crate::ui::module_handle()),
                0,
            )
        };
        match hook {
            Ok(hook) => Some(Self { hook }),
            Err(error) => {
                TARGET_HWND.with(|slot| slot.set(0));
                tracing::warn!(%error, "cat keyboard hook install failed");
                None
            }
        }
    }
}

impl Drop for CatKeyHook {
    fn drop(&mut self) {
        TARGET_HWND.with(|slot| slot.set(0));
        let _ = unsafe { UnhookWindowsHookEx(self.hook) };
    }
}

unsafe extern "system" fn kbd_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32
        && matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN)
        && let Some(info) = unsafe { (lparam.0 as *const KBDLLHOOKSTRUCT).as_ref() }
    {
        // 忽略本程序或辅助工具合成注入的按键，只响应真实物理敲击
        if (info.flags.0 & LLKHF_INJECTED.0) == 0 {
            let raw_hwnd = TARGET_HWND.with(Cell::get);
            if raw_hwnd != 0 {
                let hwnd = HWND(raw_hwnd as *mut core::ffi::c_void);
                let _ = unsafe {
                    PostMessageW(
                        Some(hwnd),
                        WM_CAT_VK,
                        WPARAM(info.vkCode as usize),
                        LPARAM(0),
                    )
                };
            }
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// 将 Windows 虚拟键码映射为紧凑清晰的气泡标签（覆盖全键盘字母/数字/功能/方向/控制/标点键）。
pub(in crate::ui::status) fn vk_to_label(vk: u32) -> &'static str {
    let code = vk as u16;
    if (0x41..=0x5A).contains(&code) {
        const LETTERS: [&str; 26] = [
            "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q",
            "R", "S", "T", "U", "V", "W", "X", "Y", "Z",
        ];
        return LETTERS[(code - 0x41) as usize];
    }
    if (0x30..=0x39).contains(&code) {
        const DIGITS: [&str; 10] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"];
        return DIGITS[(code - 0x30) as usize];
    }
    if (VK_NUMPAD0.0..=VK_NUMPAD9.0).contains(&code) {
        const DIGITS: [&str; 10] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"];
        return DIGITS[(code - VK_NUMPAD0.0) as usize];
    }
    if (VK_F1.0..=VK_F12.0).contains(&code) {
        const FKEYS: [&str; 12] = [
            "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12",
        ];
        return FKEYS[(code - VK_F1.0) as usize];
    }
    match code {
        x if x == VK_SPACE.0 => "␣",
        x if x == VK_RETURN.0 => "⏎",
        x if x == VK_BACK.0 => "⌫",
        x if x == VK_TAB.0 => "⇥",
        x if x == VK_ESCAPE.0 => "ESC",
        x if x == VK_SHIFT.0 || x == VK_LSHIFT.0 || x == VK_RSHIFT.0 => "⇧",
        x if x == VK_CONTROL.0 || x == VK_LCONTROL.0 || x == VK_RCONTROL.0 => "CTR",
        x if x == VK_MENU.0 || x == VK_LMENU.0 || x == VK_RMENU.0 => "ALT",
        x if x == VK_LWIN.0 || x == VK_RWIN.0 => "WIN",
        x if x == VK_CAPITAL.0 => "CAP",
        x if x == VK_UP.0 => "↑",
        x if x == VK_DOWN.0 => "↓",
        x if x == VK_LEFT.0 => "←",
        x if x == VK_RIGHT.0 => "→",
        x if x == VK_DELETE.0 => "DEL",
        x if x == VK_INSERT.0 => "INS",
        x if x == VK_HOME.0 => "HOM",
        x if x == VK_END.0 => "END",
        x if x == VK_PRIOR.0 => "PGU",
        x if x == VK_NEXT.0 => "PGD",
        x if x == VK_OEM_COMMA.0 => ",",
        x if x == VK_OEM_PERIOD.0 || x == VK_DECIMAL.0 => ".",
        x if x == VK_OEM_2.0 || x == VK_DIVIDE.0 => "/",
        x if x == VK_OEM_1.0 => ";",
        x if x == VK_OEM_7.0 => "'",
        x if x == VK_OEM_4.0 => "[",
        x if x == VK_OEM_6.0 => "]",
        x if x == VK_OEM_5.0 => "\\",
        x if x == VK_OEM_MINUS.0 || x == VK_SUBTRACT.0 => "-",
        x if x == VK_OEM_PLUS.0 => "=",
        x if x == VK_ADD.0 => "+",
        x if x == VK_MULTIPLY.0 => "*",
        x if x == VK_OEM_3.0 => "`",
        _ => "•",
    }
}
