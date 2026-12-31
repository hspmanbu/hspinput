//! 状态条的摆放状态与点击分发：窗口过程按 HWND 查到它，拖动中挡在工作区里、拖动结束记位置、点击按格分发动作（[`StatusAction`]）。

mod action;

use std::cell::{Cell, RefCell};
use std::sync::Arc;
use std::sync::atomic::AtomicU64;

use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;

pub(super) use self::action::StatusAction;
use super::foreground::ForegroundWatch;
use crate::dispatch::StatusEvent;
use crate::ui::StatusEvents;

/// 窗口过程也要读写的摆放状态，经 `PLACEMENTS` 按 HWND 查到。
pub(super) struct Placement {
    /// 状态条窗口。
    pub(super) hwnd: HWND,

    /// 上次合成时内容左上角在窗口里的位置（阴影 / 装饰的左、上留白，两者不一定相等），
    /// 拖动中与拖动结束时从窗口矩形反推内容左上角用；点击时把客户区坐标换成内容坐标。
    pub(super) offset: Cell<(i32, i32)>,

    /// 上次合成时内容区宽高（不含阴影 / 装饰），拖动中夹进工作区用。
    pub(super) content: Cell<(i32, i32)>,

    /// 内容左上角的屏幕坐标（物理像素）；`None` 表示还没摆放过。
    pub(super) pos: Cell<Option<(i32, i32)>>,

    /// 上次画出的第一格左边界（内容坐标）；左边的装饰点了不响应。
    pub(super) cells_start: Cell<i32>,

    /// 上次画出的各格右边界（内容坐标）与动作，从左到右；经典条点击按 x 落进哪格。
    pub(super) cells: RefCell<Vec<(i32, StatusAction)>>,

    /// 2D 打字小猫模式下的精确点击区域（内容坐标）；非空时优先按二维矩形命中。
    pub(super) regions: RefCell<Vec<(RECT, StatusAction)>>,

    /// 状态条当前是否可见（供符号面板的低级鼠标钩子跳过落在状态条上的点击）。
    pub(super) visible: Cell<bool>,

    /// 前台全屏、暂时收起了（见 [`super::fullscreen`]）。
    pub(super) fullscreen_hidden: Cell<bool>,

    /// 前台切窗后的宽限确认（见 [`super::foreground`]）。
    pub(super) foreground: ForegroundWatch,

    /// 点格 / 拖动结束 / 前台失活回给 Router。
    events: StatusEvents,
}

impl Placement {
    pub(super) fn new(
        hwnd: HWND,
        margin: i32,
        events: StatusEvents,
        ime_activity: Arc<AtomicU64>,
    ) -> Self {
        Self {
            hwnd,
            offset: Cell::new((margin, margin)),
            content: Cell::new((0, 0)),
            pos: Cell::new(None),
            cells_start: Cell::new(0),
            cells: RefCell::new(Vec::new()),
            regions: RefCell::new(Vec::new()),
            visible: Cell::new(false),
            fullscreen_hidden: Cell::new(false),
            foreground: ForegroundWatch::new(hwnd, ime_activity),
            events,
        }
    }

    pub(super) fn on_grace_timer(&self) -> bool {
        self.foreground.on_grace_timer(&self.events)
    }

    /// 拖动中：把系统算出的窗口矩形挪到内容区夹进工作区的位置，拖到任务栏、屏幕边就停住。
    pub(super) fn on_moving(&self, rect: &mut RECT) {
        let (dx, dy) = self.offset.get();
        let (x, y) = super::clamp_anchor((rect.left + dx, rect.top + dy), self.content.get());
        let (left, top) = (x - dx, y - dy);
        *rect = RECT {
            left,
            top,
            right: left + rect.right - rect.left,
            bottom: top + rect.bottom - rect.top,
        };
    }

    /// 拖动结束：从窗口矩形反推内容左上角，记下并交给 Router 写回配置。
    pub(super) fn on_moved(&self) {
        let mut rect = RECT::default();
        if unsafe { GetWindowRect(self.hwnd, &mut rect) }.is_ok() {
            let (dx, dy) = self.offset.get();
            let x = rect.left + dx;
            let y = rect.top + dy;
            self.pos.set(Some((x, y)));
            (self.events)(StatusEvent::Moved(x, y));
        }
    }

    /// 屏幕坐标是否落在当前可见的状态条内容区内。
    pub(super) fn contains_point(&self, pt: POINT) -> bool {
        if !self.visible.get() {
            return false;
        }
        let Some((ox, oy)) = self.pos.get() else {
            return false;
        };
        let (w, h) = self.content.get();
        pt.x >= ox && pt.y >= oy && pt.x < ox + w && pt.y < oy + h
    }

    /// 单击：优先按小猫模式的二维点击区域命中，否则按经典状态条 x 坐标命中。
    pub(super) fn on_click_point(&self, client_x: i32, client_y: i32) {
        let (dx, dy) = self.offset.get();
        let x = client_x - dx;
        let y = client_y - dy;
        let regions = self.regions.borrow();
        let action = if !regions.is_empty() {
            regions
                .iter()
                .find(|(rect, _)| {
                    x >= rect.left && y >= rect.top && x < rect.right && y < rect.bottom
                })
                .map(|(_, action)| *action)
        } else {
            drop(regions);
            if x < self.cells_start.get() {
                return;
            }
            self.cells
                .borrow()
                .iter()
                .find(|(right, _)| x < *right)
                .map(|(_, action)| *action)
        };
        match action {
            Some(StatusAction::ToggleMode) => (self.events)(StatusEvent::ToggleMode),
            Some(StatusAction::TogglePunctuation) => {
                (self.events)(StatusEvent::TogglePunctuation);
            }
            Some(StatusAction::OpenSymbolPanel) => (self.events)(StatusEvent::OpenSymbolPanel),
            Some(StatusAction::ToggleVoice) => (self.events)(StatusEvent::ToggleVoice),
            Some(StatusAction::OpenSettings) => crate::ui::open_settings(),
            None => {}
        }
    }
}
