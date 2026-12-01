//! 配置持久化：目标文件夹、候选文件类型场景、ignore 选项。
//!
//! 存成 `%APPDATA%\Rosmeowtis\pyrenean-lily\config.json`。`APPDATA` 不可用时静默跳过，
//! 读不出来或解析失败也静默退回默认值——持久化不该挡住主流程。

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::scenes::{self, SceneDef};

const VENDOR: &str = "Rosmeowtis";
const APP: &str = "pyrenean-lily";
const FILE: &str = "config.json";

pub struct PersistedConfig {
    pub folders: Vec<String>,
    pub scenes: Vec<SceneDef>,
    pub ignore_rules: bool,
}

impl Default for PersistedConfig {
    fn default() -> PersistedConfig {
        PersistedConfig {
            folders: Vec::new(),
            scenes: scenes::defaults(),
            ignore_rules: false,
        }
    }
}

pub fn load() -> PersistedConfig {
    config_dir().map_or_else(PersistedConfig::default, |dir| load_from(&dir))
}

/// 写失败（目录建不出来、磁盘满、被杀软锁住）只当这次没存上，用户下次改动会再试。
pub fn save(config: &PersistedConfig) {
    if let Some(dir) = config_dir() {
        save_to(&dir, config);
    }
}

fn config_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .map(|appdata| appdata.join(VENDOR).join(APP))
}

fn load_from(dir: &Path) -> PersistedConfig {
    let Ok(text) = fs::read_to_string(dir.join(FILE)) else {
        return PersistedConfig::default();
    };
    let Ok(value) = serde_json::from_str::<Value>(&text) else {
        return PersistedConfig::default();
    };
    PersistedConfig {
        folders: string_list(value.get("folders")),
        scenes: restore_scenes(value.get("scenes")),
        ignore_rules: value
            .get("ignore_rules")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    }
}

fn save_to(dir: &Path, config: &PersistedConfig) {
    let document = json!({
        "folders": config.folders.as_slice(),
        "scenes": config.scenes.iter().map(scene_to_value).collect::<Vec<Value>>(),
        "ignore_rules": config.ignore_rules,
    });
    let Ok(text) = serde_json::to_string_pretty(&document) else {
        return;
    };
    if fs::create_dir_all(dir).is_err() {
        return;
    }
    let _ = fs::write(dir.join(FILE), text);
}

/// 内置场景必须一直在：持久化里只取它的勾选状态。持久化里一条都读不出来就退回默认。
fn restore_scenes(persisted: Option<&Value>) -> Vec<SceneDef> {
    let stored: Vec<SceneDef> = persisted
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(scene_from_value).collect())
        .unwrap_or_default();
    if stored.is_empty() {
        return scenes::defaults();
    }

    let mut restored: Vec<SceneDef> = scenes::defaults()
        .into_iter()
        .filter(|scene| scene.builtin)
        .map(|mut scene| {
            let saved = stored
                .iter()
                .find(|saved| saved.builtin && saved.name == scene.name);
            if let Some(saved) = saved {
                scene.enabled = saved.enabled;
            }
            scene
        })
        .collect();
    restored.extend(stored.into_iter().filter(|scene| !scene.builtin));
    restored
}

fn scene_from_value(value: &Value) -> Option<SceneDef> {
    let name = value.get("name")?.as_str()?.trim();
    let exts = string_list(value.get("exts"));
    if name.is_empty() || exts.is_empty() {
        return None;
    }
    Some(SceneDef {
        name: name.to_owned(),
        exts,
        builtin: value
            .get("builtin")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        enabled: value
            .get("enabled")
            .and_then(Value::as_bool)
            .unwrap_or(true),
    })
}

fn scene_to_value(scene: &SceneDef) -> Value {
    json!({
        "name": scene.name.as_str(),
        "exts": scene.exts.as_slice(),
        "builtin": scene.builtin,
        "enabled": scene.enabled,
    })
}

fn string_list(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 每个用例自己的临时目录，跑完删掉。
    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pyrenean-lily-{}-{tag}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn builtin_count(scenes: &[SceneDef]) -> usize {
        scenes.iter().filter(|scene| scene.builtin).count()
    }

    #[test]
    fn round_trips_folders_scenes_and_ignore_rules() {
        let dir = scratch("roundtrip");
        let mut config = PersistedConfig {
            folders: vec!["E:/corpus".to_owned(), "D:/docs".to_owned()],
            ignore_rules: true,
            ..PersistedConfig::default()
        };
        config.scenes[0].enabled = false;
        config.scenes.push(SceneDef {
            name: "图片".to_owned(),
            exts: vec!["png".to_owned(), "jpg".to_owned()],
            builtin: false,
            enabled: false,
        });

        save_to(&dir, &config);
        let loaded = load_from(&dir);

        assert_eq!(loaded.folders, vec!["E:/corpus", "D:/docs"]);
        assert!(loaded.ignore_rules, "ignore 选项要留住");
        assert!(!loaded.scenes[0].enabled, "内置场景的勾选状态要留住");
        assert!(loaded.scenes[1].enabled);
        assert_eq!(builtin_count(&loaded.scenes), 2);
        assert!(
            loaded.scenes.iter().any(|scene| !scene.builtin
                && scene.name == "图片"
                && scene.exts == ["png", "jpg"])
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_builtin_scenes_are_added_back() {
        let dir = scratch("builtin");
        fs::create_dir_all(&dir).expect("建临时目录");
        // 只存了一个自定义场景，而且勾掉了一个内置场景：内置的两组都要补回来
        fs::write(
            dir.join(FILE),
            r#"{"folders":[],"scenes":[
                {"name":"Office 场景","exts":["pdf"],"builtin":true,"enabled":false},
                {"name":"图片","exts":["png"],"builtin":false,"enabled":true}
            ],"ignore_rules":false}"#,
        )
        .expect("写配置");

        let loaded = load_from(&dir);
        assert_eq!(builtin_count(&loaded.scenes), 2, "内置场景总是存在");
        assert!(loaded.scenes.iter().any(|s| s.name == "图片"));
        let office = loaded
            .scenes
            .iter()
            .find(|scene| scene.builtin && scene.name == "Office 场景");
        assert!(
            office.is_some_and(|scene| !scene.enabled && scene.exts == scenes::OFFICE_EXTS),
            "内置场景的后缀跟代码走，只取持久化的勾选状态"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn broken_json_falls_back_to_defaults() {
        let dir = scratch("broken");
        fs::create_dir_all(&dir).expect("建临时目录");
        fs::write(dir.join(FILE), "{ 这不是 json").expect("写坏文件");

        let loaded = load_from(&dir);
        assert!(loaded.folders.is_empty());
        assert!(!loaded.ignore_rules);
        assert_eq!(loaded.scenes.len(), scenes::defaults().len());
        assert!(loaded.scenes.iter().all(|scene| scene.enabled));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn empty_scene_list_falls_back_to_defaults() {
        let dir = scratch("empty-scenes");
        fs::create_dir_all(&dir).expect("建临时目录");
        fs::write(dir.join(FILE), r#"{"folders":["E:/corpus"],"scenes":[]}"#).expect("写配置");

        let loaded = load_from(&dir);
        assert_eq!(loaded.folders, vec!["E:/corpus"], "场景坏了不影响文件夹");
        assert_eq!(loaded.scenes.len(), scenes::defaults().len());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_config_keeps_defaults() {
        let dir = scratch("missing");
        let loaded = load_from(&dir);
        assert!(loaded.folders.is_empty());
        assert_eq!(loaded.scenes.len(), scenes::defaults().len());
    }
}
