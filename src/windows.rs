//! 关于 / 帮助两个小窗口：按需创建，之后复用同一个实例。

use std::cell::RefCell;

use slint::ComponentHandle;

use crate::{AboutWindow, App, HelpWindow};

thread_local! {
    static ABOUT: RefCell<Option<AboutWindow>> = const { RefCell::new(None) };
    static HELP: RefCell<Option<HelpWindow>> = const { RefCell::new(None) };
}

pub fn show_about(app: &App) {
    ABOUT.with(|slot| {
        if let Some(window) = slot.borrow().as_ref() {
            let _ = window.show();
            return;
        }
        let Ok(window) = AboutWindow::new() else {
            return;
        };
        window.set_engine_label(app.get_engine_label());
        window.set_ui_label("Slint 1.19 · 支持无 GPU 的软件渲染".into());
        window.set_build_label(
            format!("{} · {}", std::env::consts::OS, std::env::consts::ARCH).into(),
        );

        let weak = window.as_weak();
        window.on_closed(move || {
            if let Some(window) = weak.upgrade() {
                let _ = window.hide();
            }
        });

        let _ = window.show();
        *slot.borrow_mut() = Some(window);
    });
}

pub fn show_help() {
    HELP.with(|slot| {
        if let Some(window) = slot.borrow().as_ref() {
            let _ = window.show();
            return;
        }
        let Ok(window) = HelpWindow::new() else {
            return;
        };

        let weak = window.as_weak();
        window.on_closed(move || {
            if let Some(window) = weak.upgrade() {
                let _ = window.hide();
            }
        });

        let _ = window.show();
        *slot.borrow_mut() = Some(window);
    });
}
