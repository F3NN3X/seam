//! The screen timeout of the active power plan, plugged in and on battery, as Windows' own settings
//! page changes it. What the values mean is in `screen_off`.

use super::screen_off::{ScreenOffView, from_plan};
use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::System::Power::*;
use windows::core::GUID;

/// "Turn off display after", in the plan's Display group.
const VIDEO: GUID = GUID::from_u128(0x7516b95f_f776_4464_8c53_06167f40cc99);
const SCREEN_OFF: GUID = GUID::from_u128(0x3c0bc021_c8a8_4e07_a973_6b14cbcb2b7e);

const NOT_KEPT: &str = "Windows didn't keep that screen timeout. Set it in Windows Settings";

fn active() -> Result<GUID, String> {
    let mut plan: *mut GUID = std::ptr::null_mut();
    unsafe { PowerGetActiveScheme(None, &mut plan) }.ok().map_err(|e| e.message())?;
    let guid = unsafe { *plan };
    unsafe { LocalFree(Some(HLOCAL(plan.cast()))) };
    Ok(guid)
}

fn battery() -> Result<bool, String> {
    let mut caps = SYSTEM_POWER_CAPABILITIES::default();
    if !unsafe { GetPwrCapabilities(&mut caps) } {
        return Err("Windows doesn't say what this PC's power can do".into());
    }
    Ok(caps.SystemBatteriesPresent)
}

fn error(code: u32) -> Result<(), String> {
    match code {
        0 => Ok(()),
        c => Err(windows::core::Error::from_hresult(windows::core::HRESULT::from_win32(c)).message()),
    }
}

/// The two timeouts of `plan` as the plan keeps them.
fn read_raw(plan: &GUID) -> Result<(u32, u32), String> {
    let (mut ac, mut dc) = (0u32, 0u32);
    unsafe { PowerReadACValueIndex(None, Some(plan), Some(&VIDEO), Some(&SCREEN_OFF), &mut ac) }
        .ok()
        .map_err(|e| e.message())?;
    error(unsafe { PowerReadDCValueIndex(None, Some(plan), Some(&VIDEO), Some(&SCREEN_OFF), &mut dc) })?;
    Ok((ac, dc))
}

/// The two timeouts of `plan`, as seconds with 0 for never.
fn read_plan(plan: &GUID) -> Result<(u32, u32), String> {
    read_raw(plan).map(|(ac, dc)| (from_plan(ac), from_plan(dc)))
}

/// Write the given timeouts, then make the plan take them.
fn write_plan(plan: &GUID, ac: Option<u32>, dc: Option<u32>) -> Result<(), String> {
    if let Some(ac) = ac {
        unsafe { PowerWriteACValueIndex(None, plan, Some(&VIDEO), Some(&SCREEN_OFF), ac) }
            .ok()
            .map_err(|e| e.message())?;
    }
    if let Some(dc) = dc {
        error(unsafe { PowerWriteDCValueIndex(None, plan, Some(&VIDEO), Some(&SCREEN_OFF), dc) })?;
    }
    unsafe { PowerSetActiveScheme(None, Some(plan)) }.ok().map_err(|e| e.message())
}

/// The screen timeouts now.
pub fn read() -> Result<ScreenOffView, String> {
    let (plugged_in, on_battery) = read_plan(&active()?)?;
    let battery = battery()?;
    Ok(ScreenOffView { battery, plugged_in, on_battery: battery.then_some(on_battery) })
}

/// Set the timeouts given, read them back, and put the old ones back if Windows didn't keep them.
pub fn write(plugged_in: Option<u32>, on_battery: Option<u32>) -> Result<ScreenOffView, String> {
    if on_battery.is_some() && !battery()? {
        return Err("This PC has no battery".into());
    }
    let plan = active()?;
    let (was_ac, was_dc) = read_raw(&plan)?;
    let kept = write_plan(&plan, plugged_in, on_battery).and_then(|()| {
        let (ac, dc) = read_plan(&plan)?;
        let same = plugged_in.is_none_or(|v| v == ac) && on_battery.is_none_or(|v| v == dc);
        same.then_some(()).ok_or_else(|| NOT_KEPT.to_string())
    });
    if let Err(why) = kept {
        let _ = write_plan(&plan, plugged_in.map(|_| was_ac), on_battery.map(|_| was_dc));
        return Err(why);
    }
    read()
}
