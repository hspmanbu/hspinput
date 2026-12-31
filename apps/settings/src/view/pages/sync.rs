//! 「同步」页：统一汇总局域网剪贴板同步（设备管理、配对）与 WebDAV 加密同步。

use bamboo_slip::taffy::NodeId;
use bamboo_slip::{
    Button, RenderError, SettingRow, TextField, Ui, group, paragraph, section_title, toolbar,
};

use crate::i18n::tr;
use crate::jobs::webdav_sync;
use crate::message::{FieldId, Message};
use crate::view::Page;
use crate::view::parts::actions::with_notice;
use crate::view::parts::controls::{choice, switch, toggle_info};
use qingjian_download::webdav::is_non_lan_http;
use qingjian_platform::WEBDAV_INTERVAL_MINUTES;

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
    let lan_row = with_notice(
        ui,
        page,
        SettingRow::new(tr("experimental.clipboard_sync"))
            .info(tr("experimental.clipboard_sync_info"))
            .control(sync_toggle),
        "sync-lan",
    )?;
    let neon_row = toggle_info(
        ui,
        page,
        tr("experimental.clipboard_neon"),
        Some(tr("experimental.clipboard_neon_info")),
        ("clipboard", "sync_neon"),
        clip.sync_neon,
        !on || !clip.sync_enabled,
    )?;
    let auto_device_name = if !page.settings.clip_sync.device_name.trim().is_empty() {
        page.settings.clip_sync.device_name.trim().to_owned()
    } else {
        std::env::var("COMPUTERNAME")
            .or_else(|_| std::env::var("HOSTNAME"))
            .ok()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "H输入桌面端".to_owned())
    };
    let device_name_input = page
        .settings
        .fields
        .get(&FieldId::SyncDeviceName)
        .map(|edit| {
            TextField::new(edit)
                .placeholder(&auto_device_name)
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
        let detail = format!("留空自动生成：{auto_device_name}");
        let mut row = SettingRow::new(tr("sync.device_name")).control(input);
        if clip.device_name.trim().is_empty() {
            row = row.detail(&detail);
        }
        lan_rows.push(row.build(ui, theme)?);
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
        let join = Button::new(tr("sync.pair_connect")).primary().build(
            ui,
            theme,
            "sync-join-pair",
            Message::SyncJoinPairing,
        )?;
        let controls = toolbar(ui, theme, &[addr_input, code_input, join])?;
        pair_rows.push(
            SettingRow::new(tr("sync.manual_pair"))
                .control(controls)
                .build(ui, theme)?,
        );
    }
    out.push(group(ui, theme, &pair_rows)?);

    // WebDAV 加密跨端同步
    out.push(section_title(ui, theme, "WebDAV 加密同步")?);
    let dav = &config.webdav;
    let dav_on = dav.enabled;
    let mut dav_rows = vec![
        SettingRow::new("启用 WebDAV 同步")
            .detail("支持 HTTP/HTTPS；使用独立同步密码进行 ChaCha20-Poly1305 端到端加密")
            .control(switch(page, dav_on).build(
                ui,
                theme,
                "webdav-enabled",
                Message::set("webdav", "enabled", !dav_on),
            )?)
            .build(ui, theme)?,
    ];
    if let Some(edit) = page.settings.fields.get(&FieldId::WebdavUrl) {
        let input = TextField::new(edit)
            .placeholder("https://dav.example.com/dav")
            .width(240.0)
            .build(
                ui,
                theme,
                ("field", FieldId::WebdavUrl),
                |e| Message::Edit(FieldId::WebdavUrl, e),
                Some(Message::Commit(FieldId::WebdavUrl)),
                Some(Message::Cancel(FieldId::WebdavUrl)),
            )?;
        dav_rows.push(
            SettingRow::new("服务器地址")
                .detail(if is_non_lan_http(&dav.url) {
                    "警告：非局域网明文 HTTP 传输，请务必设置强同步密码"
                } else {
                    "失焦或回车保存"
                })
                .control(input)
                .build(ui, theme)?,
        );
    }
    if let Some(edit) = page.settings.fields.get(&FieldId::WebdavFolder) {
        let input = TextField::new(edit)
            .placeholder("hspinput")
            .width(140.0)
            .build(
                ui,
                theme,
                ("field", FieldId::WebdavFolder),
                |e| Message::Edit(FieldId::WebdavFolder, e),
                Some(Message::Commit(FieldId::WebdavFolder)),
                Some(Message::Cancel(FieldId::WebdavFolder)),
            )?;
        dav_rows.push(
            SettingRow::new("远端目录")
                .control(input)
                .build(ui, theme)?,
        );
    }
    if let Some(edit) = page.settings.fields.get(&FieldId::WebdavUser) {
        let input = TextField::new(edit).width(160.0).build(
            ui,
            theme,
            ("field", FieldId::WebdavUser),
            |e| Message::Edit(FieldId::WebdavUser, e),
            Some(Message::Commit(FieldId::WebdavUser)),
            Some(Message::Cancel(FieldId::WebdavUser)),
        )?;
        dav_rows.push(SettingRow::new("用户名").control(input).build(ui, theme)?);
    }
    if let Some(edit) = page.settings.fields.get(&FieldId::WebdavPassword) {
        let has = webdav_sync::has_secret(page.settings.config_path(), webdav_sync::ENV_PASSWORD);
        let input = TextField::new(edit)
            .secret(true)
            .placeholder(if has {
                "已设置（输入新值覆盖）"
            } else {
                "未设置"
            })
            .width(180.0)
            .build(
                ui,
                theme,
                ("field", FieldId::WebdavPassword),
                |e| Message::Edit(FieldId::WebdavPassword, e),
                Some(Message::Commit(FieldId::WebdavPassword)),
                Some(Message::Cancel(FieldId::WebdavPassword)),
            )?;
        dav_rows.push(
            SettingRow::new("WebDAV 密码")
                .detail("仅存本机 .env")
                .control(input)
                .build(ui, theme)?,
        );
    }
    if let Some(edit) = page.settings.fields.get(&FieldId::WebdavSyncPassword) {
        let has =
            webdav_sync::has_secret(page.settings.config_path(), webdav_sync::ENV_SYNC_PASSWORD);
        let input = TextField::new(edit)
            .secret(true)
            .placeholder(if has {
                "已设置（输入新值覆盖）"
            } else {
                "必填，用于加密同步包"
            })
            .width(180.0)
            .build(
                ui,
                theme,
                ("field", FieldId::WebdavSyncPassword),
                |e| Message::Edit(FieldId::WebdavSyncPassword, e),
                Some(Message::Commit(FieldId::WebdavSyncPassword)),
                Some(Message::Cancel(FieldId::WebdavSyncPassword)),
            )?;
        dav_rows.push(
            SettingRow::new("独立同步密码")
                .detail("两端必须一致，仅存本机 .env")
                .control(input)
                .build(ui, theme)?,
        );
    }
    let interval_picker = choice(
        ui,
        page,
        "webdav-interval",
        &WEBDAV_INTERVAL_MINUTES,
        dav.interval_minutes,
        |m| match m {
            0 => "仅手动/开机",
            30 => "30分钟",
            60 => "1小时",
            120 => "2小时",
            240 => "4小时",
            360 => "6小时",
            720 => "12小时",
            1440 => "24小时",
            _ => "1小时",
        },
        |m| Message::set("webdav", "interval_minutes", i64::from(m)),
    )?;
    dav_rows.push(
        SettingRow::new("定时同步间隔")
            .detail("开机首次唤出键盘自动同步一次，其余按此间隔")
            .control(interval_picker)
            .build(ui, theme)?,
    );
    dav_rows.push(toggle_info(
        ui,
        page,
        "同步通用配置",
        None,
        ("webdav", "sync_config"),
        dav.sync_config,
        !dav_on,
    )?);
    dav_rows.push(toggle_info(
        ui,
        page,
        "同步输入习惯（.qjz）",
        None,
        ("webdav", "sync_habits"),
        dav.sync_habits,
        !dav_on,
    )?);
    dav_rows.push(toggle_info(
        ui,
        page,
        "同步短语、屏蔽词与中文释义",
        None,
        ("webdav", "sync_phrases"),
        dav.sync_phrases,
        !dav_on,
    )?);
    dav_rows.push(toggle_info(
        ui,
        page,
        "同步用户词库与下载词库",
        None,
        ("webdav", "sync_dicts"),
        dav.sync_dicts,
        !dav_on,
    )?);
    dav_rows.push(toggle_info(
        ui,
        page,
        "同步云服务 API 密钥（独立开关）",
        Some("默认关闭；仅在信任个人同步密码时开启"),
        ("webdav", "sync_api_keys"),
        dav.sync_api_keys,
        !dav_on,
    )?);
    let dav_state = page.settings.webdav_job.state();
    let dav_summary = if dav_state.running {
        "正在加密同步…".to_owned()
    } else if let Some(err) = &dav_state.last_error {
        format!("上次失败：{err}")
    } else if let Some(r) = &dav_state.last_report {
        format!(
            "上次成功：上传 {} / 下载 {} / 跳过 {}",
            r.uploaded, r.downloaded, r.skipped
        )
    } else {
        "尚未同步".to_owned()
    };
    let sync_now_btn = Button::new("立即同步")
        .primary()
        .disabled(dav_state.running || !dav_on)
        .build(ui, theme, "webdav-sync-now", Message::WebdavSyncNow)?;
    dav_rows.push(
        SettingRow::new("同步状态")
            .detail(&dav_summary)
            .control(sync_now_btn)
            .build(ui, theme)?,
    );
    out.push(group(ui, theme, &dav_rows)?);
    if !dav_state.logs.is_empty() {
        let log_text = dav_state
            .logs
            .iter()
            .rev()
            .take(8)
            .rev()
            .cloned()
            .collect::<Vec<_>>()
            .join("\n");
        out.push(paragraph(
            ui,
            theme,
            &log_text,
            Some(theme.colors.secondary),
        )?);
    }

    Ok(out)
}
