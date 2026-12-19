// OpenVI is a GUI application on Windows, including standalone development builds.
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

fn main() {
    openvi_lib::run();
}
