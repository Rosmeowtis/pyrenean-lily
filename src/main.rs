mod app;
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
