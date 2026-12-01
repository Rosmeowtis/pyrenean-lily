fn main() {
    slint_build::compile("ui/main.slint").expect("slint build");

    // 资源管理器 / 任务栏 / 快捷方式 里显示的就是这里嵌的图标。
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=assets/icon.ico");
        winresource::WindowsResource::new()
            .set_icon("assets/icon.ico")
            .compile()
            .expect("windows icon resource");
    }
}
