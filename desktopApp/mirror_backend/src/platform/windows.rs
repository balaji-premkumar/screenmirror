//! Windows USB driver setup.
//!
//! libusb (rusb) on Windows can only talk to a device whose interface is
//! bound to WinUSB. Android phones in AOA accessory mode (VID 18D1, PID
//! 2D00-2D05) carry no Microsoft OS descriptors, so Windows does not bind
//! WinUSB by itself and a driver package has to be installed once.
//!
//! Two programs share this file:
//!
//! - The app asks [`driver_status`] and, on a click, [`install_driver`].
//! - `mirror-usb-setup.exe`, which the Setup wizard runs too, does the work in
//!   [`install_here`]. It is a separate program because it needs administrator
//!   rights and the app must not have them.
//!
//! The packages come from libwdi's `wdi-simple.exe`, the mechanism Zadig uses:
//! it generates and signs one per device. There is deliberately no unsigned
//! INF to fall back on. Windows rejects one every time, so it only turned "the
//! installer is missing" into a permission prompt that could not succeed.

use super::wdi::{self, SetupResult, Target};
use super::{android_interface, DriverStatus, InstallOutcome, VendorInterface};
use crate::log_event;
use mirror_i18n::codes;
use rusb::UsbContext;
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::time::{Duration, Instant};

const GOOGLE_VID: u16 = 0x18D1;
const AOA_PID_RANGE: std::ops::RangeInclusive<u16> = 0x2D00..=0x2D05;

/// Keeps console programs from flashing a window over the app.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const SETUP_TOOL: &str = "mirror-usb-setup.exe";
const WDI_TOOL: &str = "wdi-simple.exe";

/// Whether USB access is already granted.
pub(super) fn driver_status() -> DriverStatus {
    if check_driver_status() == 1 {
        DriverStatus::Ready
    } else {
        DriverStatus::NeedsInstall
    }
}

/// How long a status answer is reused. Polling asks every half second and each
/// answer walks the USB bus, which is slow on Windows.
const STATUS_TTL: Duration = Duration::from_secs(2);

static STATUS_CACHE: std::sync::Mutex<Option<(i32, Instant)>> = std::sync::Mutex::new(None);

/// 1 when USB access is in place, 0 when an install is needed.
///
/// In place means two things. Every Android phone that is plugged in opens
/// through libusb, because one with no WinUSB binding is invisible to it for
/// anything beyond listing. And the accessory the phone turns into has a driver
/// waiting, because once the phone has switched it is too late to install one.
fn check_driver_status() -> i32 {
    if let Ok(cache) = STATUS_CACHE.lock() {
        if let Some((value, when)) = *cache {
            if when.elapsed() < STATUS_TTL {
                return value;
            }
        }
    }
    let value = i32::from(ready(&attached()));
    if let Ok(mut cache) = STATUS_CACHE.lock() {
        *cache = Some((value, Instant::now()));
    }
    value
}

/// An Android device on the bus, before or after the accessory switch.
struct Attached {
    vid: u16,
    pid: u16,
    /// `None` for the accessory.
    interface: Option<VendorInterface>,
    opens: bool,
}

fn attached() -> Vec<Attached> {
    let Ok(devices) = rusb::Context::new().and_then(|ctx| ctx.devices()) else {
        return Vec::new();
    };
    devices
        .iter()
        .filter_map(|device| {
            let desc = device.device_descriptor().ok()?;
            let (vid, pid) = (desc.vendor_id(), desc.product_id());
            let interface = if is_accessory(vid, pid) {
                None
            } else {
                Some(android_interface(&device)?)
            };
            Some(Attached {
                vid,
                pid,
                interface,
                opens: can_open(&device),
            })
        })
        .collect()
}

/// Whether libusb can use the device's driver.
///
/// "Access denied" and "busy" count: they mean the driver is there and another
/// handle has it, which is the normal state during a handshake or a stream.
/// Reading them as a missing driver offered an install mid-connection.
fn can_open<T: UsbContext>(device: &rusb::Device<T>) -> bool {
    matches!(
        device.open(),
        Ok(_) | Err(rusb::Error::Access | rusb::Error::Busy)
    )
}

fn ready(devices: &[Attached]) -> bool {
    devices.iter().all(|d| d.opens)
        && (devices.iter().any(|d| d.interface.is_none()) || accessory_packages_installed())
}

fn is_accessory(vid: u16, pid: u16) -> bool {
    vid == GOOGLE_VID && AOA_PID_RANGE.contains(&pid)
}

static DRIVER_STORE_CACHE: std::sync::Mutex<Option<(String, Instant)>> =
    std::sync::Mutex::new(None);

/// `pnputil /enum-drivers`, lower-cased.
///
/// It walks the whole driver store and takes hundreds of milliseconds.
/// `check_driver_status()` is called from the UI status tick (twice a second),
/// so the answer is cached for a minute; `invalidate_driver_cache()` drops it
/// once an install has changed the store.
fn driver_store() -> String {
    const TTL: Duration = Duration::from_secs(60);

    let mut cache = DRIVER_STORE_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((text, when)) = cache.as_ref() {
        if when.elapsed() < TTL {
            return text.clone();
        }
    }

    let text = Command::new("pnputil")
        .args(["/enum-drivers"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map(|out| String::from_utf8_lossy(&out.stdout).to_lowercase())
        .unwrap_or_default();
    *cache = Some((text.clone(), Instant::now()));
    text
}

/// Whether the driver store holds a WinUSB package for `target`.
///
/// Packages this app installs are named by [`wdi::inf_name`]. Ones libwdi
/// made under any other name (an earlier version of this app, or Zadig) are
/// recognised by the hardware ID libwdi writes into the signer line.
fn package_installed(store: &str, target: &Target) -> bool {
    let hardware_id = match target.interface {
        Some(i) => format!("vid_{:04x}&pid_{:04x}&mi_{i:02x}", target.vid, target.pid),
        None => format!("vid_{:04x}&pid_{:04x}", target.vid, target.pid),
    };
    store.contains(&wdi::inf_name(target)) || store.contains(&format!("usb\\{hardware_id} (libwdi"))
}

/// Whether every accessory ID the phone can switch to has a driver waiting.
fn accessory_packages_installed() -> bool {
    let store = driver_store();
    accessory_targets().all(|t| package_installed(&store, &t))
}

/// Drop the cached answers so a freshly installed package is seen immediately
/// instead of up to a minute later.
fn invalidate_driver_cache() {
    if let Ok(mut cache) = DRIVER_STORE_CACHE.lock() {
        *cache = None;
    }
    if let Ok(mut cache) = STATUS_CACHE.lock() {
        *cache = None;
    }
}

/// Runs the setup tool as administrator and reports how it ended.
pub(super) fn install_driver() -> InstallOutcome {
    invalidate_driver_cache();
    if check_driver_status() == 1 {
        log_event!(codes::DRIVER_SETUP_WINUSB_PRESENT);
        return InstallOutcome::NotNeeded;
    }

    log_event!(codes::DRIVER_SETUP_LIBWDI_INSTALLING);
    let result = match beside_backend(SETUP_TOOL) {
        Some(tool) => run_elevated(&tool),
        None => SetupResult::ToolMissing,
    };
    invalidate_driver_cache();

    match result {
        SetupResult::Ready => log_event!(codes::DRIVER_SETUP_LIBWDI_FINISHED),
        SetupResult::NoPhone => log_event!(codes::DRIVER_SETUP_NO_PHONE),
        SetupResult::Replug => log_event!(codes::DRIVER_SETUP_REPLUG),
        SetupResult::Declined => log_event!(codes::DRIVER_SETUP_DECLINED),
        SetupResult::ToolMissing => log_event!(codes::DRIVER_SETUP_TOOL_MISSING),
        SetupResult::Rejected => {
            log_event!(codes::DRIVER_SETUP_LIBWDI_FAILED, "log" => wdi::log_path().display())
        }
    }
    result.into()
}

fn run_elevated(tool: &std::path::Path) -> SetupResult {
    let script = wdi::elevated(
        &tool.display().to_string(),
        &wdi::log_path().display().to_string(),
    );
    Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .ok()
        .and_then(|status| status.code())
        .map_or(SetupResult::Rejected, SetupResult::from_code)
}

/// A program the bundler puts beside this module.
fn beside_backend(name: &str) -> Option<std::path::PathBuf> {
    // Not the process executable's directory: that is Electrobun's `bun.exe`,
    // which lives elsewhere, and looking there never found the bundled tools.
    Some(backend_dir()?.join(name)).filter(|path| path.exists())
}

/// The directory `mirror_backend.dll` was loaded from.
fn backend_dir() -> Option<std::path::PathBuf> {
    use std::os::windows::ffi::OsStringExt;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleExW(
            flags: u32,
            address: *const u16,
            module: *mut *mut libc::c_void,
        ) -> i32;
        fn GetModuleFileNameW(module: *mut libc::c_void, buf: *mut u16, size: u32) -> u32;
    }
    const FROM_ADDRESS: u32 = 0x4;
    const UNCHANGED_REFCOUNT: u32 = 0x2;

    let mut module = std::ptr::null_mut();
    // SAFETY: the address is a function in this module and `module` is a
    // valid out-pointer; with UNCHANGED_REFCOUNT no handle needs releasing.
    let found = unsafe {
        GetModuleHandleExW(
            FROM_ADDRESS | UNCHANGED_REFCOUNT,
            backend_dir as *const u16,
            &mut module,
        )
    };
    if found == 0 {
        return None;
    }

    let mut buf = vec![0u16; 32_768];
    // SAFETY: `buf` is writable for the length passed.
    let len = unsafe { GetModuleFileNameW(module, buf.as_mut_ptr(), buf.len() as u32) } as usize;
    if len == 0 || len >= buf.len() {
        return None;
    }
    let path = std::path::PathBuf::from(std::ffi::OsString::from_wide(&buf[..len]));
    path.parent().map(std::path::Path::to_path_buf)
}

/// The accessory IDs the phone can come back as after the switch.
///
/// The handshake never asks for audio, so the phone always reappears as
/// 2D00 (accessory) or 2D01 (accessory + ADB). The audio IDs 2D02–2D05 are
/// still recognised when present but no package is installed for them.
fn accessory_targets() -> impl Iterator<Item = Target> {
    [0x2D00, 0x2D01].into_iter().map(|pid| Target {
        vid: GOOGLE_VID,
        pid,
        interface: None,
        name: wdi::ACCESSORY_NAME,
    })
}

/// What WinUSB still has to be bound to, and nothing else.
///
/// Accessory IDs whose package is already in the driver store are skipped,
/// and so are phones that already open, whatever driver made that possible.
/// Devices that are not Android phones are never considered. A phone that has
/// a package but does not open is listed again: another driver, typically the
/// vendor's from Windows Update, has taken it over since.
fn install_targets(devices: &[Attached]) -> Vec<Target> {
    let store = driver_store();
    let mut targets: Vec<Target> = accessory_targets()
        .filter(|t| !package_installed(&store, t))
        .collect();

    for device in devices.iter().filter(|d| !d.opens) {
        let target = match device.interface {
            None => Target {
                vid: device.vid,
                pid: device.pid,
                interface: None,
                name: wdi::ACCESSORY_NAME,
            },
            Some(found) => Target {
                vid: device.vid,
                pid: device.pid,
                // A single-function device is bound whole; on a composite one
                // only the chosen interface, so the phone's other functions
                // keep their drivers.
                interface: (found.interface_count > 1).then_some(found.number),
                name: wdi::PHONE_NAME,
            },
        };
        if !targets.contains(&target) {
            targets.push(target);
        }
    }
    targets
}

/// What the Setup wizard's phone page shows.
pub(super) fn survey() -> wdi::Survey {
    let devices = attached();
    wdi::Survey {
        phone: !devices.is_empty(),
        ready: ready(&devices),
        adb: super::adb_enabled(),
        takes_file_transfer: devices
            .iter()
            .any(|d| !d.opens && d.interface.is_some_and(|i| i.file_transfer)),
    }
}

/// How long Windows gets to bring the phone back with its new driver.
const REBIND_WAIT: Duration = Duration::from_secs(12);

/// Installs what is missing. Needs administrator rights.
///
/// Success means a phone was opened, not that a package was copied: a package
/// can be in the driver store while the phone still runs another driver.
pub(super) fn install_here(log: &mut dyn Write) -> SetupResult {
    let had_phone = {
        let devices = attached();
        let targets = install_targets(&devices);
        if !targets.is_empty() {
            let Some(tool) = beside_backend(WDI_TOOL) else {
                let _ = writeln!(log, "{WDI_TOOL} is not beside {SETUP_TOOL}");
                return SetupResult::ToolMissing;
            };
            let dest = std::env::temp_dir().join(format!("mirror_wdi_{}", std::process::id()));
            for target in &targets {
                install_one(&tool, &dest, target, log);
            }
            let _ = std::fs::remove_dir_all(&dest);
            invalidate_driver_cache();
        }
        !devices.is_empty()
    };

    if !accessory_packages_installed() {
        let _ = writeln!(log, "The accessory driver is not in the driver store");
        return SetupResult::Rejected;
    }
    if !had_phone {
        return SetupResult::NoPhone;
    }

    // The phone drops off the bus while its driver changes.
    let deadline = Instant::now() + REBIND_WAIT;
    loop {
        let devices = attached();
        if !devices.is_empty() && devices.iter().all(|d| d.opens) {
            return SetupResult::Ready;
        }
        if Instant::now() >= deadline {
            let _ = writeln!(log, "The phone did not open with its new driver");
            return SetupResult::Replug;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

fn install_one(tool: &std::path::Path, dest: &std::path::Path, t: &Target, log: &mut dyn Write) {
    let args = wdi::install_args(t, &dest.display().to_string());
    let _ = writeln!(log, "{WDI_TOOL} {}", args.join(" "));
    let result = Command::new(tool)
        .args(&args)
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    let _ = match result {
        Ok(out) => writeln!(
            log,
            "{}\n{}{}",
            out.status,
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ),
        Err(error) => writeln!(log, "could not start: {error}"),
    };
}

/// Removes the packages this app installed. Needs administrator rights.
///
/// Only names from [`wdi::inf_name`] are touched, so drivers from Zadig or the
/// phone's maker stay.
pub(super) fn remove_here(log: &mut dyn Write) -> bool {
    let mut ok = true;
    for package in wdi::own_packages(&driver_store()) {
        let removed = Command::new("pnputil")
            .args(["/delete-driver", &package, "/uninstall"])
            .creation_flags(CREATE_NO_WINDOW)
            .status()
            .is_ok_and(|status| status.success());
        let _ = writeln!(log, "remove {package}: {removed}");
        ok &= removed;
    }
    ok
}

/// `%APPDATA%\obs-studio` is where OBS keeps its settings, so it existing means
/// OBS has been run here. Plugins still go to [`default_obs_plugin_dir`].
pub(super) fn obs_plugin_dir() -> Option<std::path::PathBuf> {
    let config = std::path::PathBuf::from(std::env::var_os("APPDATA")?).join("obs-studio");
    config.exists().then(default_obs_plugin_dir).flatten()
}

/// OBS on Windows loads third-party plugins from
/// `%ProgramData%\obs-studio\plugins` only; it never reads `%APPDATA%` for
/// them, so a plugin installed there is silently ignored.
pub(super) fn default_obs_plugin_dir() -> Option<std::path::PathBuf> {
    Some(
        std::path::PathBuf::from(std::env::var_os("ProgramData")?)
            .join("obs-studio")
            .join("plugins"),
    )
}
