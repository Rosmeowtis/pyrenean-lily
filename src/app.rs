//! 界面与引擎之间的接线：状态、查询、结果摊平、配置栏动作。

use std::cell::RefCell;
use std::path::PathBuf;
use std::process::Command;
use std::rc::Rc;
use std::time::{Duration, Instant};

use slint::winit_030::{EventResult, WinitWindowAccessor, winit::event::WindowEvent};
use slint::{ComponentHandle, ModelRc, Timer, TimerMode, VecModel};

use crate::dnd;
use crate::plan::Plan;
use crate::results::Results;
use crate::scenes::{self, SceneDef};
use crate::serve::{Event, NoConsoleWindow, Serve};
use crate::shell;
use crate::storage::{self, PersistedConfig};
use crate::{App, Folder, MainWindow, Phase, Scene};

pub fn run() -> Result<(), slint::PlatformError> {
    let controller = Rc::new(Controller::new()?);
    controller.wire();
    controller.watch_folder_drops();
    controller.start();
    controller.ui.show()?;
    slint::run_event_loop()
}

struct State {
    results: Results,
    scenes: Vec<SceneDef>,
    folders: Vec<String>,
    filter: String,
    /// 场景编辑层正在编辑哪个场景；None = 新建
    editing: Option<usize>,
    phase: Phase,
    /// 枚举阶段按行收集候选；其余时候是 None（正文直接进 results）
    candidates: Option<Vec<String>>,
    /// 本次搜索的分批计划；枚举还没结束时是 None
    plan: Option<Plan>,
    /// 分批查询要复用的查询词与模式
    query: String,
    regex: bool,
    /// 忽略 `.gitignore` 等 ignore 规则（rgx 的 `--no-ignore`）
    ignore_rules: bool,
    last_rebuild: Instant,
    /// 拖进「添加文件夹」按钮、还没并进 folders 的目录
    dropped_folders: Vec<PathBuf>,
    /// 拖进按钮但不是目录的路径数，只用来给一句提示
    dropped_non_dirs: usize,
    /// 正拖着一个项目经过窗口（HoveredFile 到 DroppedFile / HoveredFileCancelled 之间）
    dragging_files: bool,
}

impl Default for State {
    fn default() -> State {
        State {
            results: Results::default(),
            scenes: scenes::defaults(),
            folders: Vec::new(),
            filter: String::new(),
            editing: None,
            phase: Phase::Idle,
            candidates: None,
            plan: None,
            query: String::new(),
            regex: false,
            ignore_rules: false,
            last_rebuild: Instant::now(),
            dropped_folders: Vec::new(),
            dropped_non_dirs: 0,
            dragging_files: false,
        }
    }
}

struct Controller {
    ui: MainWindow,
    rgx: RefCell<Option<PathBuf>>,
    serve: RefCell<Option<Serve>>,
    state: RefCell<State>,
    _tick: Timer,
}

impl Controller {
    fn new() -> Result<Controller, slint::PlatformError> {
        let ui = MainWindow::new()?;
        Ok(Controller {
            ui,
            rgx: RefCell::new(None),
            serve: RefCell::new(None),
            state: RefCell::new(State::default()),
            _tick: Timer::default(),
        })
    }

    fn g(&self) -> App<'_> {
        self.ui.global::<App>()
    }

    fn start(self: &Rc<Self>) {
        let (label, error) = match locate_rgx() {
            Some(path) => {
                let label = engine_label(&path).unwrap_or_else(|| "rgx".to_string());
                *self.rgx.borrow_mut() = Some(path);
                (label, None)
            }
            None => (
                "rgx".to_string(),
                Some(
                    "找不到 rgx。安装后在 PATH 或 %USERPROFILE%\\.local\\bin 里放 rgx.exe。"
                        .to_string(),
                ),
            ),
        };

        let g = self.g();
        g.set_engine_label(label.clone().into());
        g.set_phase(if error.is_some() {
            Phase::Failed
        } else {
            Phase::Idle
        });
        g.set_error_text(error.unwrap_or_default().into());
        self.state.borrow_mut().phase = g.get_phase();

        // 命令行：`pyrenean-lily [--query 关键词] <文件夹>…`。文件夹、候选类型、
        // ignore 选项沿用上次存下来的配置；命令行给了文件夹就以命令行为准。
        let saved = storage::load();
        let (cli_folders, query) = parse_args();
        {
            let mut state = self.state.borrow_mut();
            state.folders = if cli_folders.is_empty() {
                saved.folders
            } else {
                cli_folders
            };
            state.scenes = saved.scenes;
            state.ignore_rules = saved.ignore_rules;
        }
        g.set_ignore_rules(saved.ignore_rules);

        self.push_folders();
        self.push_scenes();

        if !query.is_empty() {
            self.g().set_query(query.as_str().into());
            self.search();
        }

        let weak = Rc::downgrade(self);
        self._tick
            .start(TimerMode::Repeated, Duration::from_millis(60), move || {
                if let Some(controller) = weak.upgrade() {
                    controller.tick();
                }
            });
    }

    fn wire(self: &Rc<Self>) {
        let g = self.g();
        let weak = Rc::downgrade(self);

        macro_rules! on {
            ($setter:ident, $call:ident) => {{
                let weak = weak.clone();
                g.$setter(move || {
                    if let Some(this) = weak.upgrade() {
                        this.$call();
                    }
                });
            }};
        }

        on!(on_search, search);
        on!(on_expand_all, expand_all);
        on!(on_collapse_all, collapse_all);
        on!(on_add_folder, add_folder);
        on!(on_toggle_ignore_rules, toggle_ignore_rules);
        on!(on_new_scene, new_scene);
        on!(on_save_scene, save_scene);
        on!(on_cancel_scene_edit, cancel_scene_edit);
        on!(on_reset_config, reset_config);
        on!(on_retry_engine, retry_engine);
        on!(on_open_help, open_help);
        on!(on_open_about, open_about);

        {
            let weak = weak.clone();
            g.on_select_row(move |row| {
                if let Some(this) = weak.upgrade() {
                    this.g().set_selected_row(row);
                }
            });
        }
        {
            let weak = weak.clone();
            g.on_toggle_row(move |row| {
                if let Some(this) = weak.upgrade() {
                    this.state
                        .borrow_mut()
                        .results
                        .toggle_row(row.max(0) as usize);
                    this.rebuild();
                }
            });
        }
        {
            let weak = weak.clone();
            g.on_filter_changed(move |text| {
                if let Some(this) = weak.upgrade() {
                    this.state.borrow_mut().filter = text.to_string();
                    this.rebuild();
                }
            });
        }
        {
            let weak = weak.clone();
            g.on_remove_folder(move |index| {
                if let Some(this) = weak.upgrade() {
                    let index = index.max(0) as usize;
                    if index < this.state.borrow().folders.len() {
                        this.state.borrow_mut().folders.remove(index);
                        this.push_folders();
                        this.persist();
                    }
                }
            });
        }
        {
            let weak = weak.clone();
            g.on_toggle_scene(move |index| {
                if let Some(this) = weak.upgrade() {
                    let index = index.max(0) as usize;
                    let mut state = this.state.borrow_mut();
                    if let Some(scene) = state.scenes.get_mut(index) {
                        scene.enabled = !scene.enabled;
                    }
                    drop(state);
                    this.push_scenes();
                    this.persist();
                }
            });
        }
        {
            let weak = weak.clone();
            g.on_edit_scene(move |index| {
                if let Some(this) = weak.upgrade() {
                    this.edit_scene(index.max(0) as usize);
                }
            });
        }
        {
            let weak = weak.clone();
            g.on_delete_scene(move |index| {
                if let Some(this) = weak.upgrade() {
                    this.delete_scene(index.max(0) as usize);
                }
            });
        }
        {
            let weak = weak.clone();
            g.on_open_file(move |path| {
                let Some(this) = weak.upgrade() else { return };
                if let Err(err) = shell::open_file(path.as_str()) {
                    this.set_query_error(err);
                }
            });
        }
        {
            let weak = weak.clone();
            g.on_reveal_file(move |path| {
                let Some(this) = weak.upgrade() else { return };
                if let Err(err) = shell::reveal_in_explorer(path.as_str()) {
                    this.set_query_error(err);
                }
            });
        }
        {
            let weak = weak.clone();
            g.on_copy_path(move |path| {
                let Some(this) = weak.upgrade() else { return };
                if let Err(err) = shell::copy_text(path.as_str()) {
                    this.set_query_error(err);
                }
            });
        }
    }

    // ---------- 拖放添加文件夹 ----------

    /// 资源管理器的拖放：winit 只报「有东西悬停/放下了」，不报落点，落点自己算。
    /// 只有落在「添加文件夹」按钮上才算数。
    fn watch_folder_drops(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.ui
            .window()
            .on_winit_window_event(move |window, event| {
                if let Some(this) = weak.upgrade() {
                    this.folder_drop_event(window, event);
                }
                EventResult::Propagate
            });
    }

    fn folder_drop_event(&self, window: &slint::Window, event: &WindowEvent) {
        match event {
            WindowEvent::HoveredFile(_) => self.state.borrow_mut().dragging_files = true,
            WindowEvent::HoveredFileCancelled => self.end_drag(),
            WindowEvent::DroppedFile(path) => {
                self.end_drag();
                if !self.cursor_on_add_folder(window) {
                    return;
                }
                // 一次放下多个文件夹时这里会连着来好几条，先入队，tick 里统一处理。
                let mut state = self.state.borrow_mut();
                if path.is_dir() {
                    state.dropped_folders.push(path.clone());
                } else {
                    state.dropped_non_dirs += 1;
                }
            }
            _ => {}
        }
    }

    /// 拖曳结束：熄灭按钮上的悬停高亮。
    fn end_drag(&self) {
        self.state.borrow_mut().dragging_files = false;
        let g = self.g();
        if g.get_folder_drop_active() {
            g.set_folder_drop_active(false);
        }
    }

    /// 光标在不在「添加文件夹」按钮上。系统给的是屏幕物理像素，减掉客户区原点、
    /// 除以缩放比换成窗口逻辑像素，再交给 Slint 判——按钮在 ScrollView 里滚动时也不漂。
    fn cursor_on_add_folder(&self, window: &slint::Window) -> bool {
        let Some(origin) = window
            .with_winit_window(|winit_window| winit_window.inner_position().ok())
            .flatten()
        else {
            return false;
        };
        let Some((x, y)) = dnd::cursor_screen_position() else {
            return false;
        };
        let scale = window.scale_factor();
        self.ui
            .invoke_hit_add_folder((x - origin.x) as f32 / scale, (y - origin.y) as f32 / scale)
    }

    /// 拖曳期间收不到 CursorMoved，靠定时器问系统要光标，悬停在按钮上就点亮它。
    fn refresh_drop_hover(&self) {
        let dragging = self.state.borrow().dragging_files;
        let active = dragging && self.cursor_on_add_folder(self.ui.window());
        let g = self.g();
        if g.get_folder_drop_active() != active {
            g.set_folder_drop_active(active);
        }
    }

    /// 放下的目录并进配置：去重、落成界面写法、存盘。
    fn apply_dropped_folders(&self) {
        let (dropped, non_dirs) = {
            let mut state = self.state.borrow_mut();
            (
                std::mem::take(&mut state.dropped_folders),
                std::mem::take(&mut state.dropped_non_dirs),
            )
        };
        if dropped.is_empty() && non_dirs == 0 {
            return;
        }
        let added = {
            let mut state = self.state.borrow_mut();
            dnd::merge_folders(&mut state.folders, &dropped)
        };
        if added > 0 {
            self.push_folders();
            self.persist();
        } else if non_dirs > 0 {
            self.set_query_error("只有文件夹能拖到这里添加".into());
        }
    }

    // ---------- 定时器 ----------

    fn tick(&self) {
        self.pump();
        self.rebuild_if_due();
        self.refresh_drop_hover();
        self.apply_dropped_folders();
    }

    fn pump(&self) {
        let mut finished = None;
        let mut fatal = None;
        {
            let serve = self.serve.borrow();
            let Some(serve) = serve.as_ref() else { return };
            while let Some(event) = serve.try_next() {
                match event {
                    Event::Body(line) => {
                        let mut state = self.state.borrow_mut();
                        match state.candidates.as_mut() {
                            Some(list) => list.push(line),
                            None => state.results.absorb(&line),
                        }
                    }
                    Event::Done { status, error } => {
                        finished = Some((status, error));
                        break;
                    }
                    Event::Fatal(message) => {
                        fatal = Some(message);
                        break;
                    }
                }
            }
        }

        if let Some(message) = fatal {
            self.serve.borrow_mut().take();
            self.fail(message);
            return;
        }
        if let Some((status, error)) = finished {
            self.answer(status, error);
        }
    }

    /// 一条查询（枚举或某一批）的结束帧。引擎出错就整体失败；否则按当前阶段分派。
    fn answer(&self, status: i32, error: Option<String>) {
        if status == 2 {
            self.finish(status, error);
            return;
        }
        let candidates = self.state.borrow_mut().candidates.take();
        match candidates {
            Some(files) => self.start_batches(files),
            None => self.finish_batch(),
        }
    }

    /// 候选列表到手：算出进度分母，发出第一批。
    fn start_batches(&self, files: Vec<String>) {
        let plan = Plan::new(files);
        let total = plan.total_files();
        {
            let mut state = self.state.borrow_mut();
            state.phase = Phase::Searching;
            state.plan = Some(plan);
        }

        let g = self.g();
        g.set_phase(Phase::Searching);
        g.set_candidate_files(i32::try_from(total).unwrap_or(i32::MAX));
        g.set_processed_files(0);
        g.set_progress(0.0);

        if total == 0 {
            self.finish(1, None);
            self.set_query_error("没有候选文件：先加文件夹，或者勾选更多后缀".into());
            return;
        }
        self.send_next_batch();
    }

    /// 一批搜完：推进进度，还有下一批就接着发，否则收尾。
    fn finish_batch(&self) {
        let (done, progress, finished) = {
            let mut state = self.state.borrow_mut();
            let Some(plan) = state.plan.as_mut() else {
                return;
            };
            plan.batch_finished();
            let counts = (plan.done_files(), plan.progress(), plan.finished());
            if counts.2 {
                state.plan = None;
            }
            counts
        };

        let g = self.g();
        g.set_processed_files(i32::try_from(done).unwrap_or(i32::MAX));
        g.set_progress(progress);

        // 上一批的命中已经攒齐：先摊平追加到面板，用户能看见结果在长，
        // 不至于在大目录里以为程序卡死。最终顺序在 finish() 里统一收口。
        if self.state.borrow().results.dirty {
            self.rebuild();
        }

        if finished {
            self.finish(0, None);
        } else {
            self.send_next_batch();
        }
    }

    fn send_next_batch(&self) {
        let argv = {
            let mut state = self.state.borrow_mut();
            let (query, regex, ignore_rules) =
                (state.query.clone(), state.regex, state.ignore_rules);
            let Some(plan) = state.plan.as_mut() else {
                return;
            };
            plan.next_batch()
                .map(|files| build_argv(&query, regex, ignore_rules, &files))
        };
        let Some(argv) = argv else { return };
        if let Err(err) = self.send_query(argv) {
            self.fail(err);
        }
    }

    fn rebuild_if_due(&self) {
        let due = {
            let state = self.state.borrow();
            state.results.dirty
                && (state.phase == Phase::Done
                    || state.last_rebuild.elapsed() >= Duration::from_millis(150))
        };
        if due {
            self.rebuild();
        }
    }

    // ---------- 查询 ----------

    fn search(&self) {
        let g = self.g();
        let query = g.get_query().to_string();
        if query.trim().is_empty() {
            return;
        }
        let folders = self.state.borrow().folders.clone();
        if folders.is_empty() {
            self.set_query_error("先添加至少一个目标文件夹".into());
            return;
        }

        let argv = {
            let state = self.state.borrow();
            build_list_argv(&state.scenes, &folders, state.ignore_rules)
        };

        // 上一轮还没答完就又搜：协议没有取消消息，收掉进程重来，
        // 否则上一轮的正文会混进这一轮的候选列表。
        let in_flight = {
            let state = self.state.borrow();
            state.plan.is_some() || state.candidates.is_some()
        };
        if in_flight {
            *self.serve.borrow_mut() = None;
        }

        {
            let mut state = self.state.borrow_mut();
            state.results.clear();
            state.filter.clear();
            state.phase = Phase::Enumerating;
            state.candidates = Some(Vec::new());
            state.plan = None;
            state.query = query;
            state.regex = g.get_regex_mode();
        }

        g.set_filter_text(Default::default());
        g.set_selected_row(-1);
        g.set_query_error(Default::default());
        g.set_speed_text(Default::default());
        g.set_phase(Phase::Enumerating);
        g.set_file_count(0);
        g.set_hit_count(0);
        g.set_visible_files(0);
        g.set_candidate_files(0);
        g.set_processed_files(0);
        g.set_progress(0.0);
        g.set_rows(ModelRc::new(VecModel::from(Vec::new())));

        if let Err(err) = self.send_query(argv) {
            self.fail(err);
        }
    }

    fn send_query(&self, argv: Vec<String>) -> Result<(), String> {
        if self.serve.borrow().is_none() {
            let exe = self.rgx.borrow().clone().ok_or("找不到 rgx")?;
            let serve = Serve::start(&exe)?;
            *self.serve.borrow_mut() = Some(serve);
        }
        let serve = self.serve.borrow();
        serve.as_ref().ok_or("serve 未启动")?.send(argv)
    }

    fn finish(&self, status: i32, error: Option<String>) {
        let speed = {
            let mut state = self.state.borrow_mut();
            state.phase = Phase::Done;
            state.plan = None;
            state.candidates = None;
            speed_label(state.results.bytes_searched, state.results.elapsed_secs)
        };

        let g = self.g();
        g.set_phase(Phase::Done);
        g.set_speed_text(speed.into());

        match (status, error) {
            (2, Some(message)) => {
                let message = if message.starts_with("rgx ") || message.len() > 200 {
                    // --help 之类会把整段正文塞进 error，状态栏放不下也没意义
                    "查询失败：rgx 返回了错误".to_string()
                } else {
                    message
                };
                g.set_query_error(message.into());
            }
            _ => g.set_query_error(Default::default()),
        }

        // 全部分批都回来了：分批追加时行序是到达顺序，这里统一按绝对路径字典序收口。
        // status 2（引擎出错）保持原样，别让一次失败的查询把已有顺序也搅乱。
        if status != 2 {
            self.state.borrow_mut().results.sort_by_path();
        }

        self.rebuild();
    }

    fn fail(&self, message: String) {
        {
            let mut state = self.state.borrow_mut();
            state.phase = Phase::Failed;
        }
        let g = self.g();
        g.set_phase(Phase::Failed);
        g.set_error_text(message.clone().into());
        g.set_query_error(message.into());
    }

    fn set_query_error(&self, message: String) {
        self.g().set_query_error(message.into());
    }

    // ---------- 结果 ----------

    fn rebuild(&self) {
        let (rows, files, hits, visible) = {
            let mut state = self.state.borrow_mut();
            let filter = state.filter.clone();
            let rows = state.results.flatten(&filter);
            state.last_rebuild = Instant::now();
            (
                rows,
                state.results.file_count(),
                state.results.hit_count,
                state.results.visible_files(),
            )
        };

        let g = self.g();
        let row_count = i32::try_from(rows.len()).unwrap_or(i32::MAX);
        g.set_rows(ModelRc::new(VecModel::from(rows)));
        g.set_file_count(i32::try_from(files).unwrap_or(i32::MAX));
        g.set_hit_count(i32::try_from(hits).unwrap_or(i32::MAX));
        g.set_visible_files(i32::try_from(visible).unwrap_or(i32::MAX));
        if g.get_selected_row() >= row_count {
            g.set_selected_row(-1);
        }
    }

    fn expand_all(&self) {
        self.state.borrow_mut().results.set_all_expanded(true);
        self.rebuild();
    }

    fn collapse_all(&self) {
        self.state.borrow_mut().results.set_all_expanded(false);
        self.rebuild();
    }

    // ---------- 配置栏 ----------

    fn push_folders(&self) {
        let folders: Vec<Folder> = self
            .state
            .borrow()
            .folders
            .iter()
            .map(|path| Folder {
                path: path.as_str().into(),
            })
            .collect();
        self.g().set_folders(ModelRc::new(VecModel::from(folders)));
    }

    fn push_scenes(&self) {
        let (items, enabled_count, ext_count) = {
            let state = self.state.borrow();
            let items: Vec<Scene> = state
                .scenes
                .iter()
                .map(|scene| Scene {
                    name: scene.name.as_str().into(),
                    exts: ModelRc::new(VecModel::from(
                        scene
                            .exts
                            .iter()
                            .map(|e| e.as_str().into())
                            .collect::<Vec<slint::SharedString>>(),
                    )),
                    builtin: scene.builtin,
                    enabled: scene.enabled,
                })
                .collect();
            let enabled = state.scenes.iter().filter(|s| s.enabled).count();
            (items, enabled, scenes::extension_count(&state.scenes))
        };

        let g = self.g();
        g.set_scenes(ModelRc::new(VecModel::from(items)));
        g.set_selected_scenes(i32::try_from(enabled_count).unwrap_or(i32::MAX));
        g.set_ext_count(i32::try_from(ext_count).unwrap_or(i32::MAX));
    }

    fn add_folder(&self) {
        let Some(path) = shell::pick_folder("选择要搜索的文件夹") else {
            return;
        };
        let text = shell::ui_path(&path);
        let mut state = self.state.borrow_mut();
        if state.folders.iter().any(|existing| existing == &text) {
            return;
        }
        state.folders.push(text);
        drop(state);
        self.push_folders();
        self.persist();
    }

    fn toggle_ignore_rules(&self) {
        let value = {
            let mut state = self.state.borrow_mut();
            state.ignore_rules = !state.ignore_rules;
            state.ignore_rules
        };
        self.g().set_ignore_rules(value);
        self.persist();
    }

    /// 把当前配置写回磁盘；`APPDATA` 不可用时 storage 自己静默跳过。
    fn persist(&self) {
        let state = self.state.borrow();
        storage::save(&PersistedConfig {
            folders: state.folders.clone(),
            scenes: state.scenes.clone(),
            ignore_rules: state.ignore_rules,
        });
    }

    fn new_scene(&self) {
        self.state.borrow_mut().editing = None;
        let g = self.g();
        g.set_editing_scene(-1);
        g.set_scene_sheet_open(true);
        g.set_edit_name(Default::default());
        g.set_edit_exts(Default::default());
    }

    fn edit_scene(&self, index: usize) {
        let (name, exts) = {
            let state = self.state.borrow();
            let Some(scene) = state.scenes.get(index) else {
                return;
            };
            if scene.builtin {
                return;
            }
            (scene.name.clone(), scene.exts.join(", "))
        };
        self.state.borrow_mut().editing = Some(index);
        let g = self.g();
        g.set_editing_scene(i32::try_from(index).unwrap_or(-1));
        g.set_scene_sheet_open(true);
        g.set_edit_name(name.into());
        g.set_edit_exts(exts.into());
    }

    fn delete_scene(&self, index: usize) {
        {
            let mut state = self.state.borrow_mut();
            let removable = state.scenes.get(index).is_some_and(|scene| !scene.builtin);
            if !removable {
                return;
            }
            state.scenes.remove(index);
        }
        self.push_scenes();
        self.persist();
    }

    fn save_scene(&self) {
        let g = self.g();
        let name = g.get_edit_name().trim().to_string();
        let exts = scenes::parse_exts(&g.get_edit_exts());
        if name.is_empty() || exts.is_empty() {
            self.set_query_error("场景名称和后缀清单都要填".into());
            return;
        }

        {
            let mut state = self.state.borrow_mut();
            match state.editing {
                Some(index) if index < state.scenes.len() => {
                    let scene = &mut state.scenes[index];
                    scene.name = name;
                    scene.exts = exts;
                }
                _ => state.scenes.push(SceneDef {
                    name,
                    exts,
                    builtin: false,
                    enabled: true,
                }),
            }
            state.editing = None;
        }

        g.set_scene_sheet_open(false);
        self.push_scenes();
        self.persist();
    }

    fn cancel_scene_edit(&self) {
        self.state.borrow_mut().editing = None;
        self.g().set_scene_sheet_open(false);
    }

    fn reset_config(&self) {
        {
            let mut state = self.state.borrow_mut();
            state.scenes = scenes::defaults();
            state.ignore_rules = false;
        }
        self.g().set_ignore_rules(false);
        self.push_scenes();
        self.persist();
    }

    fn retry_engine(&self) {
        *self.serve.borrow_mut() = None;
        match locate_rgx() {
            Some(path) => {
                let label = engine_label(&path).unwrap_or_else(|| "rgx".to_string());
                *self.rgx.borrow_mut() = Some(path);
                let g = self.g();
                g.set_engine_label(label.into());
                g.set_error_text(Default::default());
                g.set_query_error(Default::default());
                g.set_phase(Phase::Idle);
                self.state.borrow_mut().phase = Phase::Idle;
            }
            None => self.fail("仍然找不到 rgx".into()),
        }
    }

    fn open_help(&self) {
        crate::windows::show_help();
    }

    fn open_about(&self) {
        let g = self.g();
        crate::windows::show_about(&g);
    }
}

/// 位置参数是目标文件夹，`--query <关键词>` 让它在启动时立刻搜一次。
fn parse_args() -> (Vec<String>, String) {
    let mut folders = Vec::new();
    let mut query = String::new();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--query" => query = args.next().unwrap_or_default(),
            path => {
                let path = path.replace('\\', "/");
                if std::path::Path::new(&path).is_dir() {
                    folders.push(path);
                }
            }
        }
    }
    (folders, query)
}

/// 枚举候选：`--files` 走 rgx 自己的遍历，glob 与 ignore 规则和搜索时一致。
fn build_list_argv(scenes: &[SceneDef], folders: &[String], ignore_rules: bool) -> Vec<String> {
    let mut argv = vec!["--files".to_string()];
    if ignore_rules {
        argv.push("--no-ignore".to_string());
    }
    for glob in scenes::union_globs(scenes) {
        argv.push("--glob".to_string());
        argv.push(glob);
    }
    argv.extend(folders.iter().cloned());
    argv
}

/// 一批候选文件的查询：路径显式列出来，不再带 `--glob`。
fn build_argv(query: &str, regex: bool, ignore_rules: bool, files: &[String]) -> Vec<String> {
    let mut argv = vec!["--json".to_string()];
    if ignore_rules {
        argv.push("--no-ignore".to_string());
    }
    if !regex {
        argv.push("--fixed-strings".to_string());
    }
    argv.push("--regexp".to_string());
    argv.push(query.to_string());
    argv.extend(files.iter().cloned());
    argv
}

fn speed_label(bytes: u64, seconds: f64) -> String {
    if bytes == 0 || seconds <= 0.0 {
        return String::new();
    }
    format!("{:.1} MB/s", bytes as f64 / 1_000_000.0 / seconds)
}

/// 找 rgx：优先用与自身 exe 同目录的那份——发行包里 rgx 就跟在旁边，
/// PATH 上恰好还有别的同名程序时不能让它混进来。`PYRENEAN_RGX` 留给开发调试。
fn locate_rgx() -> Option<PathBuf> {
    let sibling = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("rgx.exe")))
        .filter(|path| path.is_file());
    if let Some(path) = sibling {
        return Some(path);
    }

    if let Ok(path) = std::env::var("PYRENEAN_RGX") {
        let path = PathBuf::from(path);
        if path.is_file() {
            return Some(path);
        }
    }
    if let Ok(home) = std::env::var("USERPROFILE") {
        let candidate = PathBuf::from(home)
            .join(".local")
            .join("bin")
            .join("rgx.exe");
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    // 交给 PATH 解析
    Command::new("rgx")
        .arg("--version")
        .no_console_window()
        .output()
        .ok()
        .filter(|out| out.status.success())
        .map(|_| PathBuf::from("rgx"))
}

fn engine_label(exe: &std::path::Path) -> Option<String> {
    let output = Command::new(exe)
        .arg("--version")
        .no_console_window()
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    let mut lines = text.lines();
    let version = lines.next()?.trim().to_string();
    let formats = lines
        .next()?
        .trim()
        .strip_prefix("formats:")
        .map(|list| list.split(',').filter(|f| !f.trim().is_empty()).count())?;
    Some(format!("{version} · {formats} 种格式"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NO_IGNORE: &str = "--no-ignore";

    #[test]
    fn ignore_rules_switch_reaches_both_queries() {
        let folders = vec!["E:/corpus".to_string()];
        let scenes = scenes::defaults();

        let listed = build_list_argv(&scenes, &folders, true);
        assert!(
            listed.iter().any(|arg| arg == NO_IGNORE),
            "枚举候选时也要忽略规则"
        );
        assert!(
            !build_list_argv(&scenes, &folders, false)
                .iter()
                .any(|arg| arg == NO_IGNORE)
        );

        let files = vec!["E:/corpus/a.rs".to_string()];
        let argv = build_argv("pmt", false, true, &files);
        assert!(
            argv.iter().any(|arg| arg == NO_IGNORE),
            "查询时也要忽略规则"
        );
        assert_eq!(
            argv.last(),
            Some(&"E:/corpus/a.rs".to_string()),
            "候选路径在末尾"
        );
        assert!(
            !build_argv("pmt", false, false, &files)
                .iter()
                .any(|arg| arg == NO_IGNORE)
        );
    }
}
