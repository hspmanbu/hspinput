//! 接上窗口框架：建树、处理消息、字体，以及窗口的显隐。

use std::sync::Arc;
use std::sync::mpsc;

#[cfg(windows)]
use bamboo_slip::system_fonts;
use bamboo_slip::taffy::NodeId;
use bamboo_slip::{
    App, Edit, FamilyList, FamilyTable, Key, KeyCode, RenderError, TextEdit, TextPainter, Ui,
    Waker, WindowCommand, set_clipboard,
};

use super::ClipboardApp;
use super::menu::OpenedMenu;
use super::message::Message;
use crate::link::Pairing;
use crate::system;
use crate::view;

/// 代码用的等宽字体，按顺序挑系统里有的。
#[cfg(windows)]
const MONO_FONTS: &[&str] = &["Cascadia Mono", "Consolas", "Courier New"];
#[cfg(target_os = "macos")]
const MONO_FONTS: &[&str] = &["SF Mono", "Menlo", "Courier New"];

/// 界面字体：Windows 11 的；没有时回到引擎的 Segoe UI。macOS 直接用引擎的系统字体。
#[cfg(windows)]
const UI_FONTS: &[&str] = &["Segoe UI Variable", FamilyList::SYSTEM];
#[cfg(target_os = "macos")]
const UI_FONTS: &[&str] = &[FamilyList::SYSTEM];

/// 上面那个字体在 DirectWrite 里的字族名，找文件要用它；加载后字体库里叫 `Segoe UI Variable`。
#[cfg(windows)]
const UI_FONT_FILES: &[&str] = &["Segoe UI Variable Text"];

/// macOS 的字体库只带界面与汉字字体，等宽字体按文件加；SF Mono 随系统装在这里（13 起），Menlo 一直有。
#[cfg(target_os = "macos")]
const MONO_FONT_FILES: &[&str] = &[
    "/System/Library/Fonts/SFNSMono.ttf",
    "/System/Library/Fonts/Menlo.ttc",
];

/// 图标字体：Windows 11 的，Windows 10 的。macOS 没有，按钮图标自己画（`view::icons`）。
#[cfg(windows)]
const ICON_FONTS: &[&str] = &["Segoe Fluent Icons", "Segoe MDL2 Assets"];
#[cfg(target_os = "macos")]
const ICON_FONTS: &[&str] = &[];

/// 字体库里还没有、要另外加载的字体文件。
#[cfg(windows)]
fn font_files() -> Vec<std::path::PathBuf> {
    MONO_FONTS
        .iter()
        .chain(ICON_FONTS)
        .chain(UI_FONT_FILES)
        .flat_map(|name| system_fonts::family_files(name))
        .collect()
}

#[cfg(target_os = "macos")]
fn font_files() -> Vec<std::path::PathBuf> {
    MONO_FONT_FILES
        .iter()
        .map(std::path::PathBuf::from)
        .filter(|path| path.is_file())
        .collect()
}

impl App for ClipboardApp {
    type Message = Message;

    fn view(
        &self,
        ui: &mut Ui<Message>,
        scale: f32,
        size: (u32, u32),
    ) -> Result<NodeId, RenderError> {
        view::view(ui, self, scale, size)
    }

    fn update(&mut self, message: Message) -> bool {
        match message {
            Message::Search(_) if self.hotkey_still_held() => {}
            // 卡片横着排、搜索框又是空的：左右键没有光标可挪，用来换卡片
            Message::Search(Edit::Key(press))
                if self.edge.horizontal()
                    && self.search.text().is_empty()
                    && matches!(press.key, KeyCode::ArrowLeft | KeyCode::ArrowRight) =>
            {
                self.move_selection(press.key == KeyCode::ArrowRight);
            }
            Message::Search(edit) => {
                let before = self.search.text().to_owned();
                if let Some(copied) = self.search.apply(&edit) {
                    set_clipboard(&copied);
                }
                if self.search.text() != before {
                    self.reload();
                }
            }
            Message::Move(_) | Message::PasteSelected if self.showing_devices => {}
            Message::Close if self.showing_devices => self.close_devices(),
            Message::OpenDevices => {
                // Windows 方案 A：设备管理统一在设置页「同步」中进行
                #[cfg(windows)]
                {
                    if let Ok(exe) = std::env::current_exe() {
                        let settings_exe = exe.with_file_name("hspinput-settings.exe");
                        let _ = std::process::Command::new(settings_exe)
                            .args(["--page", "sync"])
                            .spawn();
                    }
                    self.dismiss();
                }
                #[cfg(not(windows))]
                {
                    self.showing_devices = true;
                    if let Some(service) = self.link.service() {
                        service.set_watching(true);
                    }
                    self.pair_status.clear();
                    self.name_edit = TextEdit::new(self.shown_name());
                }
            }
            Message::OpenSettingsSync => {
                if let Ok(exe) = std::env::current_exe() {
                    let settings_exe = exe.with_file_name("hspinput-settings.exe");
                    let _ = std::process::Command::new(settings_exe)
                        .args(["--page", "sync"])
                        .spawn();
                }
                self.dismiss();
            }
            Message::CloseDevices => self.close_devices(),
            Message::NameChange(edit) => {
                if let Some(copied) = self.name_edit.apply(&edit) {
                    set_clipboard(&copied);
                }
            }
            Message::NameSave => self.save_name(),
            Message::PairShowCode => {
                let code = self.link.service().map(|service| service.begin_pairing());
                match code {
                    Some(Ok(code)) => {
                        self.pair_status.clear();
                        self.pairing = Pairing::Showing(code);
                    }
                    Some(Err(error)) => tracing::warn!(%error, "cannot make a pairing code"),
                    None => {}
                }
            }
            Message::PairEnter(address) => {
                self.pair_status.clear();
                self.pairing = Pairing::Entering {
                    address: TextEdit::new(address.as_str()),
                    code: TextEdit::new(""),
                };
            }
            Message::PairAddress(edit) => {
                if let Pairing::Entering { address, .. } = &mut self.pairing
                    && let Some(copied) = address.apply(&edit)
                {
                    set_clipboard(&copied);
                }
            }
            Message::PairCode(edit) => {
                if let Pairing::Entering { code, .. } = &mut self.pairing
                    && let Some(copied) = code.apply(&edit)
                {
                    set_clipboard(&copied);
                }
            }
            Message::PairSubmit => self.submit_pairing(),
            Message::PairCancel => self.cancel_pairing(),
            Message::Unpair(device_id) => {
                if let Some(service) = self.link.service()
                    && let Err(error) = service.unpair(&device_id)
                {
                    tracing::warn!(%error, "cannot unpair");
                }
            }
            Message::Move(down) => self.move_selection(down),
            // 菜单开着时回车、Esc 只管菜单
            Message::PasteSelected | Message::Close if self.menu.is_some() => self.menu = None,
            Message::PasteSelected => self.paste(self.selected),
            Message::Paste(index) => self.paste(index),
            Message::Copy(index) => self.copy(index),
            Message::Filter(filter) => {
                self.filter = filter;
                self.list_generation += 1;
                self.reload();
            }
            Message::OpenMenu(index, position) => {
                self.selected = index;
                self.menu = Some(OpenedMenu { index, position });
            }
            Message::MenuPick(pick) => self.pick_menu(pick),
            Message::CloseMenu => self.menu = None,
            Message::EditChange(edit) => {
                if let Some(editing) = &mut self.editing
                    && let Some(copied) = editing.text.apply(&edit)
                {
                    set_clipboard(&copied);
                }
            }
            Message::EditSave => self.save_edit(),
            Message::EditCancel => self.editing = None,
            Message::Close => self.dismiss(),
        }
        true
    }

    fn setup(&mut self, text: &mut TextPainter) {
        text.load_fonts(&font_files());
        let mut table = FamilyTable::new(FamilyList::system());
        let chain = MONO_FONTS.iter().map(|name| (*name).to_owned()).collect();
        self.mono = table.intern(FamilyList(chain));
        let chain = ICON_FONTS.iter().map(|name| (*name).to_owned()).collect();
        self.icon_font = table.intern(FamilyList(chain));
        let chain = UI_FONTS.iter().map(|name| (*name).to_owned()).collect();
        self.ui_font = table.intern(FamilyList(chain));
        text.use_families(&Arc::new(table));
    }

    fn set_waker(&mut self, waker: Waker) {
        let (sender, receiver) = mpsc::channel();
        self.signals = Some(receiver);
        self.link.set_outbox(sender.clone(), waker.clone());
        self.link.apply(&self.settings);
        if let Some(watch) = self.watch.take() {
            system::spawn_listener(watch, sender, waker.clone());
        }
        let (ctl_tx, ctl_rx) = mpsc::channel();
        let bridge = crate::ipc_ctl::CtlBridge::new(
            Arc::new(std::sync::Mutex::new(self.ctl_snapshot())),
            ctl_tx,
        );
        crate::ipc_ctl::spawn(bridge.clone(), waker);
        self.ctl_bridge = Some(bridge);
        self.ctl_rx = Some(ctl_rx);
    }

    fn wake(&mut self) -> bool {
        let Some(signals) = self.signals.take() else {
            return self.drain_ctl();
        };
        let mut changed = false;
        while let Ok(signal) = signals.try_recv() {
            self.handle(signal);
            changed = true;
        }
        self.signals = Some(signals);
        changed |= self.drain_ctl();
        changed
    }

    fn spotlight(&self) -> Option<Key> {
        let item = self.items.get(self.selected)?;
        Some(Key::ROOT.child(view::row_key(item)))
    }

    /// 点到别处就收起。
    fn set_active(&mut self, active: bool) {
        if !active && self.visible {
            self.hide();
        }
    }

    fn take_window_command(&mut self) -> Option<WindowCommand> {
        self.command.take()
    }

    fn set_system_dark(&mut self, dark: bool) {
        self.dark = self.forced_dark.unwrap_or(dark);
    }
}

impl ClipboardApp {
    fn ctl_snapshot(&self) -> crate::ipc_ctl::CtlSnapshot {
        use qingjian_clipboard_sync::PeerStatus;
        let service = self.link.service();
        let peers = service
            .map(|s| {
                s.peer_states()
                    .into_iter()
                    .map(|p| crate::ipc_ctl::PeerInfo {
                        id: p.peer.device_id,
                        name: p.peer.name,
                        status: match p.status {
                            PeerStatus::Connected => "connected",
                            PeerStatus::Connecting => "connecting",
                            PeerStatus::Unreachable => "unreachable",
                        }
                        .to_owned(),
                        last_seen: p.peer.last_seen,
                    })
                    .collect()
            })
            .unwrap_or_default();
        let nearby = service
            .map(|s| {
                s.nearby()
                    .into_iter()
                    .map(|n| crate::ipc_ctl::NearbyInfo {
                        id: n.device_id,
                        name: n.name,
                        model: n.model,
                        address: n.address.to_string(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let pairing_code = match &self.pairing {
            Pairing::Showing(code) => Some(code.clone()),
            _ => None,
        };
        crate::ipc_ctl::CtlSnapshot {
            running: service.is_some(),
            device_name: self.shown_name(),
            pairing_code,
            pair_status: self.pair_status.clone(),
            peers,
            nearby,
        }
    }

    fn drain_ctl(&mut self) -> bool {
        let Some(rx) = self.ctl_rx.take() else {
            return false;
        };
        let mut changed = false;
        while let Ok(cmd) = rx.try_recv() {
            changed = true;
            match cmd {
                crate::ipc_ctl::CtlCommand::GetState => {}
                crate::ipc_ctl::CtlCommand::SetWatching { watching } => {
                    if let Some(service) = self.link.service() {
                        service.set_watching(watching);
                    }
                }
                crate::ipc_ctl::CtlCommand::BeginPairing => {
                    if let Some(Ok(code)) = self.link.service().map(|s| s.begin_pairing()) {
                        self.pair_status.clear();
                        self.pairing = Pairing::Showing(code);
                    }
                }
                crate::ipc_ctl::CtlCommand::CancelPairing => self.cancel_pairing(),
                crate::ipc_ctl::CtlCommand::JoinPairing { address, code } => {
                    if let (Some(service), Ok(addr)) = (
                        self.link.service(),
                        address.trim().parse::<std::net::SocketAddr>(),
                    ) {
                        self.pair_status.clear();
                        service.join_pairing(addr, code.trim().to_owned());
                    } else {
                        self.pair_status = crate::i18n::tr("devices.bad_address").to_owned();
                    }
                }
                crate::ipc_ctl::CtlCommand::Unpair { device_id } => {
                    if let Some(service) = self.link.service() {
                        let _ = service.unpair(&device_id);
                    }
                }
                crate::ipc_ctl::CtlCommand::Refresh => self.link.changed(),
            }
        }
        self.ctl_rx = Some(rx);
        if let Some(bridge) = &self.ctl_bridge {
            bridge.publish(self.ctl_snapshot());
        }
        changed
    }
}
