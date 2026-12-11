//! Minimal log for the Android build (shows up in `adb logcat`).

pub fn log<S: AsRef<str>>(msg: S) {
    eprintln!("[popbro] {}", msg.as_ref());
}
