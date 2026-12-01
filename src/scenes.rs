//! 候选文件类型场景：两组内置 + 若干自定义；选中后按后缀取并集去重。

pub const OFFICE_EXTS: &[&str] = &["doc", "docx", "xls", "xlsx", "ppt", "pptx", "pdf"];
pub const CODE_EXTS: &[&str] = &[
    "rs", "py", "ts", "js", "go", "java", "md", "markdown", "log",
];

#[derive(Clone)]
pub struct SceneDef {
    pub name: String,
    pub exts: Vec<String>,
    pub builtin: bool,
    pub enabled: bool,
}

impl SceneDef {
    fn new(name: &str, exts: &[&str], builtin: bool) -> SceneDef {
        SceneDef {
            name: name.to_owned(),
            exts: exts.iter().map(|e| (*e).to_owned()).collect(),
            builtin,
            enabled: true,
        }
    }
}

pub fn defaults() -> Vec<SceneDef> {
    vec![
        SceneDef::new("Office 场景", OFFICE_EXTS, true),
        SceneDef::new("编程场景", CODE_EXTS, true),
        SceneDef::new("合同台账", &["docx", "pdf", "xlsx"], false),
        SceneDef::new("日志归档", &["log", "txt"], false),
    ]
}

/// 用户填的「筛选条件」→ 后缀清单：逗号或空白分隔，去掉 `*.` 前缀，小写、去重。
pub fn parse_exts(input: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for token in input.split([',', '，', ';', '；', '、', ' ', '\t', '\n']) {
        let cleaned = token
            .trim()
            .trim_start_matches("*.")
            .trim_start_matches('.');
        if cleaned.is_empty() {
            continue;
        }
        let lowered = cleaned.to_lowercase();
        if !out.contains(&lowered) {
            out.push(lowered);
        }
    }
    out
}

/// 选中场景的后缀并集。出现 `*`（所有类型）时返回空 = 不加 `--glob`。
pub fn union_globs(scenes: &[SceneDef]) -> Vec<String> {
    let mut exts: Vec<&String> = Vec::new();
    for scene in scenes.iter().filter(|s| s.enabled) {
        if scene.exts.iter().any(|e| e == "*") {
            return Vec::new();
        }
        for ext in &scene.exts {
            if !exts.contains(&ext) {
                exts.push(ext);
            }
        }
    }
    exts.into_iter().map(|e| format!("*.{e}")).collect()
}

pub fn extension_count(scenes: &[SceneDef]) -> usize {
    let mut exts: Vec<&str> = Vec::new();
    for scene in scenes.iter().filter(|s| s.enabled) {
        for ext in &scene.exts {
            if !exts.contains(&ext.as_str()) {
                exts.push(ext.as_str());
            }
        }
    }
    exts.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_exts_normalizes_and_dedupes() {
        assert_eq!(parse_exts("*.DOCX, pdf   docx"), vec!["docx", "pdf"]);
        assert_eq!(parse_exts(" .Rs；md "), vec!["rs", "md"]);
        assert!(parse_exts("  ").is_empty());
    }

    #[test]
    fn union_takes_enabled_scenes_only() {
        let mut list = defaults();
        assert!(union_globs(&list).contains(&"*.xls".to_string()));
        list[0].enabled = false;
        assert!(!union_globs(&list).contains(&"*.xls".to_string()));
        // 编程 9 种 + 合同台账 3 种 + 日志归档（log 与编程重复，只加 txt）
        assert_eq!(extension_count(&list), CODE_EXTS.len() + 4);
    }

    #[test]
    fn star_means_every_type() {
        let mut list = vec![SceneDef::new("全部", &["*"], false)];
        assert!(union_globs(&list).is_empty(), "空 glob 列表 = 不加 --glob");
        list[0].enabled = false;
        assert!(union_globs(&list).is_empty());
    }
}
