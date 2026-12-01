//! 系统集成：用默认程序打开、在资源管理器中定位、复制到剪贴板、选文件夹。

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

/// 界面里的路径一律是 `/` 分隔（`rgx --json` 与选目录都这样），而 `explorer.exe` 只认 `\`：
/// 传正斜杠它解析不出来，会退回打开 shell 的默认文件夹（用户机器上是「文档」）。
fn native_path(path: &str) -> String {
    path.replace('/', "\\")
}

/// `native_path` 的反向：选目录、命令行参数、拖进来的文件夹都先落成界面的写法。
pub fn ui_path(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// `explorer.exe <file>` 走系统文件关联，效果等同 ShellExecute 的 open。
pub fn open_file(path: &str) -> Result<(), String> {
    Command::new("explorer.exe")
        .arg(native_path(path))
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("无法打开 {}: {e}", path))
}

pub fn reveal_in_explorer(path: &str) -> Result<(), String> {
    Command::new("explorer.exe")
        // 路径自己带引号：带空格的路径交给 Command 自动加引号，会把 `/select,` 一起包进引号里
        .raw_arg(format!("/select,\"{}\"", native_path(path)))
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

#[cfg(test)]
mod tests {
    use super::{native_path, ui_path};
    use std::path::Path;

    #[test]
    fn explorer_needs_backslashes() {
        assert_eq!(native_path("E:/corpus/a.zip"), "E:\\corpus\\a.zip");
        assert_eq!(native_path("E:/my dir/f.txt"), "E:\\my dir\\f.txt");
        assert_eq!(native_path("E:\\corpus\\b.txt"), "E:\\corpus\\b.txt");
    }

    #[test]
    fn folders_use_slashes_in_the_ui() {
        assert_eq!(ui_path(Path::new("E:\\corpus\\my dir")), "E:/corpus/my dir");
        assert_eq!(ui_path(Path::new("E:/corpus")), "E:/corpus");
    }
}
