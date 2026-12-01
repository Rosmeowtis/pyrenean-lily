//! 系统集成：用默认程序打开、在资源管理器中定位、复制到剪贴板、选文件夹。

use std::path::PathBuf;
use std::process::Command;

/// `explorer.exe <file>` 走系统文件关联，效果等同 ShellExecute 的 open。
pub fn open_file(path: &str) -> Result<(), String> {
    Command::new("explorer.exe")
        .arg(path)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("无法打开 {}: {e}", path))
}

pub fn reveal_in_explorer(path: &str) -> Result<(), String> {
    Command::new("explorer.exe")
        .arg(format!("/select,{path}"))
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("无法定位 {}: {e}", path))
}

pub fn copy_text(text: &str) -> Result<(), String> {
    arboard::Clipboard::new()
        .and_then(|mut clipboard| clipboard.set_text(text.to_owned()))
        .map_err(|e| format!("写剪贴板失败: {e}"))
}

pub fn pick_folder(title: &str) -> Option<PathBuf> {
    rfd::FileDialog::new().set_title(title).pick_folder()
}
