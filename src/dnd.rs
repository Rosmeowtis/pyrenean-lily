//! 从资源管理器拖文件夹进窗口：光标位置与文件夹清单合并。

use std::path::PathBuf;

use crate::shell::ui_path;

/// 光标在屏幕上的物理像素坐标。
///
/// 拖文件时 Windows 走 OLE `IDropTarget`：winit 只把 DragEnter/Drop 里的路径发出来，
/// 坐标被丢掉，拖曳期间也不会派发 `CursorMoved`。所以落点只能自己问系统，
/// 拿到的是屏幕坐标，减掉窗口客户区原点即得窗口内坐标。
pub fn cursor_screen_position() -> Option<(i32, i32)> {
    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }

    unsafe extern "system" {
        fn GetCursorPos(point: *mut Point) -> i32;
    }

    let mut point = Point { x: 0, y: 0 };
    // SAFETY: GetCursorPos 只往传入的指针里写两个 i32，point 是栈上有效的 POINT。
    let ok = unsafe { GetCursorPos(&mut point) } != 0;
    ok.then_some((point.x, point.y))
}

/// 把拖进来的目录并进文件夹清单：落成界面用的 `/` 写法，已经在清单里的跳过。
/// 返回真正新增的条数。
pub fn merge_folders(existing: &mut Vec<String>, dropped: &[PathBuf]) -> usize {
    let before = existing.len();
    for path in dropped {
        let text = ui_path(path);
        if !existing.contains(&text) {
            existing.push(text);
        }
    }
    existing.len() - before
}

#[cfg(test)]
mod tests {
    use super::merge_folders;
    use std::path::PathBuf;

    fn path(text: &str) -> PathBuf {
        PathBuf::from(text)
    }

    #[test]
    fn dropped_folders_land_in_ui_form_without_duplicates() {
        let mut folders = vec!["E:/corpus".to_string()];
        let added = merge_folders(
            &mut folders,
            &[
                path("E:\\corpus"),
                path("E:\\work\\notes"),
                path("E:/work/notes"),
            ],
        );
        assert_eq!(added, 1, "同一个目录的不同写法只算一条");
        assert_eq!(
            folders,
            vec!["E:/corpus".to_string(), "E:/work/notes".to_string()]
        );
    }

    #[test]
    fn dropped_folders_keep_their_order() {
        let mut folders: Vec<String> = Vec::new();
        assert_eq!(
            merge_folders(&mut folders, &[path("E:\\b"), path("E:\\a")]),
            2
        );
        assert_eq!(folders, vec!["E:/b".to_string(), "E:/a".to_string()]);
    }

    #[test]
    fn nothing_dropped_changes_nothing() {
        let mut folders = vec!["E:/a".to_string()];
        assert_eq!(merge_folders(&mut folders, &[]), 0);
        assert_eq!(folders, vec!["E:/a".to_string()]);
    }
}
