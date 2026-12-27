//! Building the `wdi-simple` command that installs WinUSB for Android devices.
//!
//! Windows needs a driver bound to a device before libusb can open it. That
//! applies to the phone twice: once as the plain MTP/ADB device it is when
//! plugged in (so the accessory switch can be requested), and again as the
//! accessory it becomes afterwards. libwdi's `wdi-simple` creates and signs a
//! driver package on the spot, which is what makes this a single UAC prompt
//! instead of a manual Zadig session.
//!
//! The commands are assembled here, not in `windows.rs`, so they compile and
//! are tested on every platform: quoting mistakes in an elevated command are
//! exactly the kind of bug that is expensive to find on a Windows machine.

#![cfg_attr(not(windows), allow(dead_code))]

/// The manufacturer name written into every package we install. libwdi still
/// lists itself as the provider, so packages are recognised by [`inf_name`].
pub const PROVIDER: &str = "ScreenMirror";

/// One device to bind WinUSB to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub vid: u16,
    pub pid: u16,
    /// The interface to bind on a composite device. `None` binds the whole
    /// device, which is right for a single-function accessory.
    pub interface: Option<u8>,
    pub name: &'static str,
}

pub const ACCESSORY_NAME: &str = "Android Accessory (ScreenMirror)";
pub const PHONE_NAME: &str = "Android Phone (ScreenMirror)";

/// The INF name a package for `t` is installed under, e.g.
/// `mirror_04e8_6860_mi03.inf`.
///
/// libwdi names every package `usb_device.inf` by default, and the driver
/// store keeps that as the package's original name, so without this nothing
/// told our packages apart from anyone else's and each launch installed them
/// all again. Lower case, because the driver store is searched lower-cased.
pub fn inf_name(t: &Target) -> String {
    let interface = t
        .interface
        .map(|i| format!("_mi{i:02x}"))
        .unwrap_or_default();
    format!("mirror_{:04x}_{:04x}{interface}.inf", t.vid, t.pid)
}

/// How a driver setup ended. The numbers are `mirror-usb-setup.exe`'s exit
/// codes, which the Setup wizard (`installer/windows/setup.iss`) also reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupResult {
    /// The phone opens. Nothing left to do.
    Ready,
    /// The accessory driver is in place, but no phone was plugged in, so the
    /// phone's own driver could not be set up.
    NoPhone,
    /// Everything is installed and the phone needs replugging to use it.
    Replug,
    /// A file this app ships is missing.
    ToolMissing,
    /// Windows did not accept a package.
    Rejected,
    /// The administrator prompt was dismissed.
    Declined,
}

/// Windows' own code for a dismissed administrator prompt.
const ERROR_CANCELLED: i32 = 1223;

impl SetupResult {
    #[must_use]
    pub const fn code(self) -> i32 {
        match self {
            SetupResult::Ready => 0,
            SetupResult::NoPhone => 10,
            SetupResult::Replug => 11,
            SetupResult::ToolMissing => 13,
            SetupResult::Rejected => 14,
            SetupResult::Declined => ERROR_CANCELLED,
        }
    }

    /// Anything unknown, a crash included, is a failed install.
    #[must_use]
    pub const fn from_code(code: i32) -> Self {
        match code {
            0 => SetupResult::Ready,
            10 => SetupResult::NoPhone,
            11 => SetupResult::Replug,
            13 => SetupResult::ToolMissing,
            ERROR_CANCELLED => SetupResult::Declined,
            _ => SetupResult::Rejected,
        }
    }
}

/// What is plugged in, for the Setup wizard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Survey {
    pub phone: bool,
    pub ready: bool,
    pub adb: bool,
    /// Setting this phone up takes the interface Explorer copies files over.
    pub takes_file_transfer: bool,
}

impl Survey {
    /// An INI section, which is what Inno Setup can read without a parser.
    #[must_use]
    pub fn to_ini(self) -> String {
        format!(
            "[usb]\r\nphone={}\r\nready={}\r\nadb={}\r\nfiles={}\r\n",
            u8::from(self.phone),
            u8::from(self.ready),
            u8::from(self.adb),
            u8::from(self.takes_file_transfer),
        )
    }
}

/// Where the setup tool writes what it did, for a bug report.
#[must_use]
pub fn log_path() -> std::path::PathBuf {
    std::env::temp_dir().join("mirror-usb-setup.log")
}

/// The `wdi-simple` arguments that install a package for `t`.
pub fn install_args(t: &Target, dest: &str) -> Vec<String> {
    let mut args = vec![
        "--vid".to_string(),
        format!("0x{:04X}", t.vid),
        "--pid".to_string(),
        format!("0x{:04X}", t.pid),
    ];
    if let Some(interface) = t.interface {
        args.extend(["--iid".to_string(), interface.to_string()]);
    }
    for (flag, value) in [
        ("--type", "0"),
        ("--name", t.name),
        ("--manufacturer", PROVIDER),
        ("--inf", &inf_name(t)),
        ("--dest", dest),
    ] {
        args.extend([flag.to_string(), value.to_string()]);
    }
    args
}

/// The published names (`oem12.inf`) of the packages this app installed, from
/// lower-cased `pnputil /enum-drivers` output.
///
/// The labels in that output are translated, so only the values are read: a
/// published name, then the original name on the next line.
pub fn own_packages(store: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut published = None;
    for value in store
        .lines()
        .map(|line| line.rsplit(':').next().unwrap_or("").trim())
    {
        let is_oem = value
            .strip_prefix("oem")
            .and_then(|rest| rest.strip_suffix(".inf"))
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
        if is_oem {
            published = Some(value.to_string());
        } else if let Some(name) = published.take() {
            if value.starts_with("mirror_") && value.ends_with(".inf") {
                found.push(name);
            }
        }
    }
    found
}

/// Quotes `s` as a single-quoted PowerShell string.
fn ps_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

/// The PowerShell that runs the setup tool as administrator, waits, and exits
/// with its code. Dismissing the prompt makes `Start-Process` throw.
pub fn elevated(tool: &str, log: &str) -> String {
    // Start-Process joins its arguments with spaces and adds no quotes.
    let quoted_log = format!("\"{log}\"");
    format!(
        "try {{ $p = Start-Process -FilePath {} -ArgumentList 'install','--log',{} \
         -Verb RunAs -WindowStyle Hidden -Wait -PassThru -ErrorAction Stop; exit $p.ExitCode }} \
         catch {{ exit {ERROR_CANCELLED} }}",
        ps_quote(tool),
        ps_quote(&quoted_log),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn accessory(pid: u16) -> Target {
        Target {
            vid: 0x18D1,
            pid,
            interface: None,
            name: ACCESSORY_NAME,
        }
    }

    #[test]
    fn a_whole_device_target_has_no_interface_flag() {
        let args = install_args(&accessory(0x2D01), "C:\\Temp\\w");
        assert_eq!(
            args[..6],
            ["--vid", "0x18D1", "--pid", "0x2D01", "--type", "0"]
        );
        assert!(!args.contains(&"--iid".to_string()));
    }

    #[test]
    fn a_composite_phone_binds_one_interface() {
        let phone = Target {
            vid: 0x04E8,
            pid: 0x6860,
            interface: Some(3),
            name: PHONE_NAME,
        };
        let args = install_args(&phone, "d");
        assert_eq!(args[4..6], ["--iid", "3"]);
        assert!(args.contains(&"mirror_04e8_6860_mi03.inf".to_string()));
    }

    #[test]
    fn a_whole_device_package_is_named_by_its_ids() {
        assert_eq!(inf_name(&accessory(0x2D01)), "mirror_18d1_2d01.inf");
    }

    #[test]
    fn a_quote_in_a_path_cannot_end_the_string() {
        // A user named O'Brien has a profile path with a single quote in it.
        let s = elevated("C:\\Users\\O'Brien\\t.exe", "C:\\Users\\O'Brien\\a b.log");
        assert!(s.contains("'C:\\Users\\O''Brien\\t.exe'"));
        assert!(s.contains("'\"C:\\Users\\O''Brien\\a b.log\"'"));
    }

    #[test]
    fn exit_codes_round_trip_and_unknown_ones_are_failures() {
        for result in [
            SetupResult::Ready,
            SetupResult::NoPhone,
            SetupResult::Replug,
            SetupResult::ToolMissing,
            SetupResult::Rejected,
            SetupResult::Declined,
        ] {
            assert_eq!(SetupResult::from_code(result.code()), result);
        }
        assert_eq!(
            SetupResult::from_code(-1_073_741_819),
            SetupResult::Rejected
        );
    }

    #[test]
    fn only_our_own_packages_are_removed() {
        let store = "\
published name:     oem12.inf\n\
original name:      mirror_18d1_2d01.inf\n\
provider name:      libwdi\n\n\
veröffentlichter name: oem7.inf\n\
originalname:       samsung_android.inf\n\
provider name:      libwdi\n";
        assert_eq!(own_packages(store), ["oem12.inf"]);
    }

    #[test]
    fn the_wizard_reads_the_same_exit_codes() {
        let script = include_str!("../../../installer/windows/setup.iss");
        for (name, result) in [
            ("RESULT_READY", SetupResult::Ready),
            ("RESULT_NO_PHONE", SetupResult::NoPhone),
            ("RESULT_REPLUG", SetupResult::Replug),
            ("RESULT_TOOL_MISSING", SetupResult::ToolMissing),
            ("RESULT_DECLINED", SetupResult::Declined),
        ] {
            let line = format!("{name} = {};", result.code());
            assert!(script.contains(&line), "setup.iss lacks `{line}`");
        }
    }
}
