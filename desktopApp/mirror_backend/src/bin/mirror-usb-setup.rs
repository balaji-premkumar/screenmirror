//! Windows USB driver setup, run by the Setup wizard and by the app.
//!
//! Everything it does is in `mirror_backend.dll`, which is always beside it;
//! see `platform::setup_tool`. It is a program of its own because installing a
//! driver needs administrator rights and the app must not have them.

// A console program would flash a window each time the wizard checks the phone.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
#[link(name = "mirror_backend", kind = "raw-dylib")]
extern "C" {
    fn usb_setup_main() -> i32;
}

#[cfg(windows)]
fn main() {
    // SAFETY: the function takes nothing and reads only the command line.
    std::process::exit(unsafe { usb_setup_main() });
}

#[cfg(not(windows))]
fn main() {
    println!("USB access on this system is set up from inside the app.");
}
