// release 下不弹黑色控制台；debug 保留，方便看日志，也不影响 cargo test。
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod dnd;
mod plan;
mod results;
mod scenes;
mod serve;
mod shell;
mod storage;
mod windows;

slint::include_modules!();

fn main() -> Result<(), slint::PlatformError> {
    app::run()
}
