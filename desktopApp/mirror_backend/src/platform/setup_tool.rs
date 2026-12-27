//! What `mirror-usb-setup` does. The program itself, in
//! `src/bin`, only calls [`crate::ffi::usb_setup_main`].
//!
//! ```text
//! mirror-usb-setup status --out FILE   what is plugged in, as an INI file
//! mirror-usb-setup install [--log FILE]   install what is missing (elevated)
//! mirror-usb-setup remove [--log FILE]    remove our packages (elevated)
//! ```
//!
//! Only Windows needs it.

/// Runs one command and returns the process exit code: 2 for a usage error,
/// otherwise see [`super::wdi::SetupResult`].
pub fn run(args: &[String]) -> i32 {
    use super::{imp, wdi};
    use std::io::Write;

    let option = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
    };
    let open_log = || -> Box<dyn Write> {
        let path = option("--log").map_or_else(wdi::log_path, std::path::PathBuf::from);
        match std::fs::File::create(path) {
            Ok(file) => Box::new(file),
            Err(_) => Box::new(std::io::sink()),
        }
    };

    match args.first().map(String::as_str) {
        Some("status") => {
            let ini = imp::survey().to_ini();
            match option("--out") {
                Some(path) => i32::from(std::fs::write(path, ini).is_err()),
                None => {
                    print!("{ini}");
                    0
                }
            }
        }
        Some("install") => {
            let mut log = open_log();
            let result = imp::install_here(&mut *log);
            let _ = writeln!(log, "result: {result:?}");
            result.code()
        }
        Some("remove") => i32::from(!imp::remove_here(&mut *open_log())),
        _ => {
            eprintln!("usage: mirror-usb-setup status|install|remove [--out FILE] [--log FILE]");
            2
        }
    }
}
