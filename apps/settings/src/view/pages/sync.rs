//! 「同步」页：统一汇总局域网剪贴板同步（设备管理、配对）与 WebDAV 加密同步。

use bamboo_slip::taffy::NodeId;
use bamboo_slip::{
    Button, RenderError, SettingRow, TextField, Ui, group, paragraph, section_title, toolbar,
};

use crate::i18n::tr;
use crate::message::{FieldId, Message};
use crate::view::Page;
use crate::view::parts::controls::{switch, toggle_info};

pub fn sync(ui: &mut Ui<Message>, page: &Page) -> Result<Vec<NodeId>, RenderError> {
    let theme = &page.theme;
    let config = &page.settings.config;
    let clip = &config.clipboard;
    let on = clip.enabled;
    let mut out = Vec::new();

    out.push(section_title(ui, theme, tr("sync.section_lan"))?);

    let sync_toggle = switch(page, clip.sync_enabled).build(
        ui,
        theme,
        "sync-lan-enabled",
        Message::set("clipboard", "sync_enabled", !clip.sync_enabled),
    )?;
    let lan_row = SettingRow::new(tr("experimental.clipboard_sync"))
        .info(tr("experimental.clipboard_sync_info"))
        .control(sync_toggle)
        .build(ui, theme)?;
    let neon_row = toggle_info(
        ui,
        page,
        tr("experimental.clipboard_neon"),
        Some(tr("experimental.clipboard_neon_info")),
        ("clipboard", "sync_neon"),
        clip.sync_neon,
        !on || !clip.sync_enabled,
    )?;
    let device_name_input = page.settings.fields.get(&FieldId::SyncDeviceName).map(|edit| {
        TextField::new(edit)
            .width(180.0)
            .build(
                ui,
                theme,
                ("field", FieldId::SyncDeviceName),
                |e| Message::Edit(FieldId::SyncDeviceName, e),
                Some(Message::Commit(FieldId::SyncDeviceName)),
                Some(Message::Cancel(FieldId::SyncDeviceName)),
            )
    });
    let mut lan_rows = vec![lan_row, neon_row];
    if let Some(Ok(input)) = device_name_input {
        lan_rows.push(
            SettingRow::new(tr("sync.device_name"))
                .control(input)
                .build(ui, theme)?,
        );
    }
    out.push(group(ui, theme, &lan_rows)?);

    let status_text = if let Some(err) = &page.settings.clip_sync_error {
        err.clone()
    } else if !page.settings.clip_sync.running {
        tr("sync.service_stopped").to_owned()
    } else if !page.settings.clip_sync.pair_status.is_empty() {
        page.settings.clip_sync.pair_status.clone()
    } else {
        tr("sync.service_running").to_owned()
    };
    let status_note = paragraph(ui, theme, &status_text, Some(theme.colors.secondary))?;
    let refresh_btn =
        Button::new(tr("sync.refresh")).build(ui, theme, "sync-refresh", Message::SyncRefresh)?;
    out.push(toolbar(ui, theme, &[status_note, refresh_btn])?);

    // 已配对设备
    out.push(section_title(ui, theme, tr("sync.paired"))?);
    let mut peer_rows = Vec::new();
    for peer in &page.settings.clip_sync.peers {
        let status = match peer.status.as_str() {
            "connected" => tr("sync.connected"),
            "connecting" => tr("sync.connecting"),
            _ => tr("sync.unreachable"),
        };
        let unpair = Button::new(tr("sync.unpair")).build(
            ui,
            theme,
            ("sync-unpair", peer.id.as_str()),
            Message::SyncUnpair(peer.id.clone()),
        )?;
        peer_rows.push(
            SettingRow::new(&peer.name)
                .detail(status)
                .control(unpair)
                .build(ui, theme)?,
        );
    }
    if peer_rows.is_empty() {
        peer_rows.push(paragraph(
            ui,
            theme,
            tr("sync.no_peers"),
            Some(theme.colors.secondary),
        )?);
    }
    out.push(group(ui, theme, &peer_rows)?);

    // 附近设备与配对操作
    out.push(section_title(ui, theme, tr("sync.pairing"))?);
    let mut pair_rows = Vec::new();
    for nearby in &page.settings.clip_sync.nearby {
        if page
            .settings
            .clip_sync
            .peers
            .iter()
            .any(|p| p.id == nearby.id)
        {
            continue;
        }
        let info = format!("{} · {}", nearby.model, nearby.address);
        pair_rows.push(
            SettingRow::new(&nearby.name)
                .detail(&info)
                .build(ui, theme)?,
        );
    }
    if let Some(code) = &page.settings.clip_sync.pairing_code {
        let cancel = Button::new(tr("sync.cancel_pair")).build(
            ui,
            theme,
            "sync-cancel-pair",
            Message::SyncCancelPairing,
        )?;
        pair_rows.push(
            SettingRow::new(tr("sync.pairing_code"))
                .detail(code)
                .control(cancel)
                .build(ui, theme)?,
        );
    } else {
        let show = Button::new(tr("sync.show_code")).build(
            ui,
            theme,
            "sync-show-code",
            Message::SyncBeginPairing,
        )?;
        pair_rows.push(
            SettingRow::new(tr("sync.show_code_hint"))
                .control(show)
                .build(ui, theme)?,
        );
    }
    if let (Some(addr_edit), Some(code_edit)) = (
        page.settings.fields.get(&FieldId::SyncPairAddress),
        page.settings.fields.get(&FieldId::SyncPairCode),
    ) {
        let addr_input = TextField::new(addr_edit)
            .placeholder("192.168.x.x:53319")
            .width(160.0)
            .build(
                ui,
                theme,
                ("field", FieldId::SyncPairAddress),
                |e| Message::Edit(FieldId::SyncPairAddress, e),
                None,
                None,
            )?;
        let code_input = TextField::new(code_edit)
            .placeholder("6 位配对码")
            .width(96.0)
            .build(
                ui,
                theme,
                ("field", FieldId::SyncPairCode),
                |e| Message::Edit(FieldId::SyncPairCode, e),
                Some(Message::SyncJoinPairing),
                None,
            )?;
        let join = Button::new(tr("sync.pair_connect"))
            .primary()
            .build(ui, theme, "sync-join-pair", Message::SyncJoinPairing)?;
        let controls = toolbar(ui, theme, &[addr_input, code_input, join])?;
        pair_rows.push(
            SettingRow::new(tr("sync.manual_pair"))
                .control(controls)
                .build(ui, theme)?,
        );
    }
    out.push(group(ui, theme, &pair_rows)?);

    Ok(out)
}
