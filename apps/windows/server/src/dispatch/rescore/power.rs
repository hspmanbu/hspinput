//! Windows 电源状态检测（供知意「自动」档按供电与低电量模式动态切换）。

/// 返回 `(是否使用电池, 是否低电量/省电模式)`；非 Windows 平台或 API 调用失败时按插电正常算。
#[cfg(windows)]
pub(super) fn power_state() -> (bool, bool) {
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

    let mut status = SYSTEM_POWER_STATUS::default();
    if unsafe { GetSystemPowerStatus(&mut status) }.is_err() {
        return (false, false);
    }
    // ACLineStatus: 0 = 离线/电池，1 = 插电，255 = 未知。
    let on_battery = status.ACLineStatus == 0;
    // SystemStatusFlag: 1 = Windows 省电模式开启；电量 ≤ 20% 也视为低电量。
    let low_battery = on_battery && status.BatteryLifePercent <= 20;
    let low_power = status.SystemStatusFlag == 1 || low_battery;
    (on_battery, low_power)
}

#[cfg(not(windows))]
pub(super) fn power_state() -> (bool, bool) {
    (false, false)
}
