//! `--json` 正文 → 按文件分组的命中，再摊平成 ListView 用的可见行。
//!
//! 一级是文件、二级是命中行；「展开/折叠」「按文件名筛选」都只是重新摊平，不重新扫描。

use std::collections::HashMap;

use serde_json::Value;
use slint::{ModelRc, SharedString, VecModel};

use crate::{ResultRow, Segment};

struct Hit {
    line: i32,
    segments: Vec<Segment>,
}

struct Group {
    /// 分组键，也是排最终结果时的字典序依据（容器命中保留 `!内层路径`）
    raw_path: String,
    /// 双击要打开的那个文件：容器命中去掉 `!` 之后的部分
    open_path: String,
    dir: String,
    name: String,
    /// 「容器 · docx」这类标签，普通命中为空
    container: String,
    hits: Vec<Hit>,
    expanded: bool,
}

impl Group {
    fn new(raw_path: &str) -> Group {
        let (open_path, container) = split_container(raw_path);
        let (dir, name) = split_dir_name(raw_path);
        Group {
            raw_path: raw_path.to_owned(),
            open_path,
            dir,
            name,
            container,
            hits: Vec::new(),
            expanded: false,
        }
    }
}

#[derive(Default)]
pub struct Results {
    groups: Vec<Group>,
    by_path: HashMap<String, usize>,
    /// 摊平后每一行属于哪个分组，展开/折叠时按行号回查
    row_owner: Vec<usize>,
    visible_files: usize,
    pub hit_count: usize,
    pub bytes_searched: u64,
    pub elapsed_secs: f64,
    pub dirty: bool,
}

impl Results {
    pub fn clear(&mut self) {
        self.groups.clear();
        self.by_path.clear();
        self.row_owner.clear();
        self.hit_count = 0;
        self.bytes_searched = 0;
        self.elapsed_secs = 0.0;
        self.dirty = true;
    }

    pub fn file_count(&self) -> usize {
        self.groups.len()
    }

    /// 吃一行 `--json` 记录。解析不了的行（协议噪声）直接跳过。
    pub fn absorb(&mut self, line: &str) {
        let line = line.trim_end();
        if line.is_empty() {
            return;
        }
        let Ok(record) = serde_json::from_str::<Value>(line) else {
            return;
        };
        match record.get("type").and_then(Value::as_str) {
            Some("match") => self.push_match(&record),
            Some("summary") => self.read_summary(&record),
            _ => {}
        }
    }

    fn push_match(&mut self, record: &Value) {
        let Some(raw_path) = record.pointer("/data/path/text").and_then(Value::as_str) else {
            return;
        };
        let text = record
            .pointer("/data/lines/text")
            .and_then(Value::as_str)
            .unwrap_or("");
        let number = record
            .pointer("/data/line_number")
            .and_then(Value::as_i64)
            .unwrap_or(0);
        let ranges = submatch_ranges(record);
        let hit = Hit {
            line: i32::try_from(number).unwrap_or_default(),
            segments: segments(text.trim_end_matches(['\r', '\n']), &ranges),
        };

        let index = match self.by_path.get(raw_path) {
            Some(&index) => index,
            None => {
                let index = self.groups.len();
                self.groups.push(Group::new(raw_path));
                self.by_path.insert(raw_path.to_owned(), index);
                index
            }
        };
        if let Some(group) = self.groups.get_mut(index) {
            group.hits.push(hit);
        }
        self.hit_count += 1;
        self.dirty = true;
    }

    /// 分批搜索时每条查询各有一份 summary，所以是累加而不是覆盖。
    fn read_summary(&mut self, record: &Value) {
        if let Some(bytes) = record
            .pointer("/data/stats/bytes_searched")
            .and_then(Value::as_u64)
        {
            self.bytes_searched += bytes;
        }
        if let Some(nanos) = record
            .pointer("/data/elapsed_total/nanos")
            .and_then(Value::as_u64)
        {
            self.elapsed_secs += nanos as f64 / 1e9;
        }
    }

    /// 摊平成可见行；filter 只按文件名过滤，不重新扫描。
    pub fn flatten(&mut self, filter: &str) -> Vec<ResultRow> {
        let needle = filter.trim().to_lowercase();
        let mut rows = Vec::with_capacity(self.groups.len() + self.hit_count);
        let mut owners = Vec::with_capacity(rows.capacity());
        let mut visible_files = 0;

        for (index, group) in self.groups.iter().enumerate() {
            if !needle.is_empty() && !group.name.to_lowercase().contains(&needle) {
                continue;
            }
            rows.push(ResultRow {
                is_file: true,
                path: group.open_path.as_str().into(),
                dir: group.dir.as_str().into(),
                name: group.name.as_str().into(),
                line: 0,
                segments: ModelRc::new(VecModel::from(Vec::<Segment>::new())),
                count: i32::try_from(group.hits.len()).unwrap_or(i32::MAX),
                container: group.container.as_str().into(),
                expanded: group.expanded,
            });
            owners.push(index);
            visible_files += 1;

            if !group.expanded {
                continue;
            }
            for hit in &group.hits {
                rows.push(ResultRow {
                    is_file: false,
                    path: group.open_path.as_str().into(),
                    dir: SharedString::new(),
                    name: SharedString::new(),
                    line: hit.line,
                    segments: ModelRc::new(VecModel::from(hit.segments.clone())),
                    count: 0,
                    container: SharedString::new(),
                    expanded: false,
                });
                owners.push(index);
            }
        }

        self.row_owner = owners;
        self.visible_files = visible_files;
        self.dirty = false;
        rows
    }

    /// 当前筛选下可见的文件数
    pub fn visible_files(&self) -> usize {
        self.visible_files
    }

    pub fn toggle_row(&mut self, row: usize) {
        if let Some(&index) = self.row_owner.get(row)
            && let Some(group) = self.groups.get_mut(index)
        {
            group.expanded = !group.expanded;
            self.dirty = true;
        }
    }

    pub fn set_all_expanded(&mut self, expanded: bool) {
        for group in &mut self.groups {
            group.expanded = expanded;
        }
        self.dirty = true;
    }

    /// 全部分批跑完后按绝对路径的字典序收口。分批追加时行序是到达顺序，
    /// 同一目录的文件会被后来的批插到前面若干批中间，所以最后统一重排一次。
    pub fn sort_by_path(&mut self) {
        self.groups.sort_by(|a, b| a.raw_path.cmp(&b.raw_path));
        // by_path 存的是下标，重排后必须跟着重建，否则后来的命中会挂到别的文件上
        self.by_path = self
            .groups
            .iter()
            .enumerate()
            .map(|(index, group)| (group.raw_path.clone(), index))
            .collect();
        self.dirty = true;
    }
}

fn submatch_ranges(record: &Value) -> Vec<(usize, usize)> {
    record
        .pointer("/data/submatches")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let start = item.get("start").and_then(Value::as_u64)?;
                    let end = item.get("end").and_then(Value::as_u64)?;
                    Some((usize::try_from(start).ok()?, usize::try_from(end).ok()?))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// 把一行切成「普通 / 命中」交替的片段，位置来自 submatches 的字节偏移。
fn segments(line: &str, ranges: &[(usize, usize)]) -> Vec<Segment> {
    let mut out = Vec::new();
    let mut cursor = 0;
    for &(start, end) in ranges {
        if start < cursor {
            continue;
        }
        let (Some(plain), Some(hit)) = (line.get(cursor..start), line.get(start..end)) else {
            continue;
        };
        if !plain.is_empty() {
            out.push(Segment {
                text: plain.into(),
                highlighted: false,
            });
        }
        if !hit.is_empty() {
            out.push(Segment {
                text: hit.into(),
                highlighted: true,
            });
        }
        cursor = end;
    }
    if let Some(rest) = line.get(cursor..)
        && !rest.is_empty()
    {
        out.push(Segment {
            text: rest.into(),
            highlighted: false,
        });
    }
    out
}

fn split_container(raw_path: &str) -> (String, String) {
    let Some(bang) = raw_path.find('!') else {
        return (raw_path.to_owned(), String::new());
    };
    let outer = &raw_path[..bang];
    let label = match outer.rsplit_once('.') {
        Some((_, ext)) if !ext.is_empty() && !ext.contains('/') => {
            format!("容器 · {}", ext.to_lowercase())
        }
        _ => "容器".to_string(),
    };
    (outer.to_owned(), label)
}

fn split_dir_name(raw_path: &str) -> (String, String) {
    match raw_path.rfind('/') {
        Some(slash) => (
            raw_path[..=slash].to_owned(),
            raw_path[slash + 1..].to_owned(),
        ),
        None => (String::new(), raw_path.to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use slint::Model;

    fn match_line(path: &str, line: i64, text: &str, ranges: &str) -> String {
        format!(
            r#"{{"type":"match","data":{{"path":{{"text":"{path}"}},"lines":{{"text":"{text}"}},"line_number":{line},"submatches":[{ranges}]}}}}"#
        )
    }

    #[test]
    fn groups_by_file_and_splits_submatches() {
        let mut results = Results::default();
        results.absorb(&match_line(
            "E:/corpus/a.zip!docs/a.md",
            13,
            "pmt is here\\n",
            r#"{"start":0,"end":3}"#,
        ));
        results.absorb(&match_line(
            "E:/corpus/b.txt",
            2,
            "x pmt\\n",
            r#"{"start":2,"end":5}"#,
        ));

        assert_eq!(results.file_count(), 2);
        assert_eq!(results.hit_count, 2);
        assert!(results.dirty, "新到的命中要求重新摊平");

        let rows = results.flatten("");
        assert_eq!(rows.len(), 2, "默认折叠，只有两个文件行");
        assert!(rows[0].is_file);
        assert_eq!(rows[0].container.as_str(), "容器 · zip");
        assert_eq!(
            rows[0].path.as_str(),
            "E:/corpus/a.zip",
            "容器命中要打开外层文件"
        );
        assert_eq!(rows[0].dir.as_str(), "E:/corpus/a.zip!docs/");
        assert_eq!(rows[0].count, 1);

        results.toggle_row(0);
        let rows = results.flatten("");
        assert_eq!(rows.len(), 3);
        let hit = &rows[1];
        assert!(!hit.is_file);
        assert_eq!(hit.line, 13);
        let segments: Vec<(String, bool)> = hit
            .segments
            .iter()
            .map(|s| (s.text.to_string(), s.highlighted))
            .collect();
        assert_eq!(
            segments,
            vec![("pmt".to_string(), true), (" is here".to_string(), false)]
        );
        assert_eq!(results.visible_files(), 2);
    }

    #[test]
    fn filter_matches_file_name_only() {
        let mut results = Results::default();
        results.absorb(&match_line(
            "E:/corpus/alpha.rs",
            1,
            "hit\\n",
            r#"{"start":0,"end":3}"#,
        ));
        results.absorb(&match_line(
            "E:/corpus/beta.rs",
            1,
            "hit\\n",
            r#"{"start":0,"end":3}"#,
        ));

        assert_eq!(results.flatten("beta").len(), 1);
        assert_eq!(results.visible_files(), 1);
        assert_eq!(results.flatten("").len(), 2);
    }

    #[test]
    fn sort_by_path_orders_files_and_keeps_rows_working() {
        let mut results = Results::default();
        for path in [
            "E:/corpus/c.rs",
            "E:/corpus/pkg/a.zip!docs/a.md",
            "E:/corpus/a.rs",
            "E:/corpus/b.rs",
        ] {
            results.absorb(&match_line(path, 1, "hit\\n", r#"{"start":0,"end":3}"#));
        }
        let first = results.flatten("");
        assert_eq!(first[0].name.as_str(), "c.rs", "排序前按到达顺序");

        results.sort_by_path();
        assert!(results.dirty, "重排后要重新摊平");
        let rows = results.flatten("");
        let names: Vec<&str> = rows.iter().map(|row| row.name.as_str()).collect();
        assert_eq!(
            names,
            vec!["a.rs", "b.rs", "c.rs", "a.md"],
            "按绝对路径字典序，容器命中排在外层路径该在的位置"
        );

        // 重排后 by_path 仍然指对：新命中要挂到已有分组上，而不是新开一个
        results.absorb(&match_line(
            "E:/corpus/c.rs",
            7,
            "more\\n",
            r#"{"start":0,"end":4}"#,
        ));
        let rows = results.flatten("");
        assert_eq!(rows.len(), 4, "没有多出分组");
        assert_eq!(rows[2].name.as_str(), "c.rs");
        assert_eq!(rows[2].count, 2, "c.rs 的第二条命中落回了原来的分组");

        // 展开/折叠按行号回查分组，重排后依然有效
        results.toggle_row(2);
        let rows = results.flatten("");
        assert_eq!(rows.len(), 6);
        assert!(!rows[3].is_file);
        assert_eq!(rows[3].path.as_str(), "E:/corpus/c.rs");
    }

    #[test]
    fn summary_feeds_scan_speed() {
        let mut results = Results::default();
        results.absorb(
            r#"{"type":"summary","data":{"elapsed_total":{"nanos":2000000},"stats":{"bytes_searched":4000000}}}"#,
        );
        assert_eq!(results.bytes_searched, 4_000_000);
        assert!((results.elapsed_secs - 0.002).abs() < f64::EPSILON);

        // 分批：每批一份 summary，累计成整次搜索的量
        results.absorb(
            r#"{"type":"summary","data":{"elapsed_total":{"nanos":1000000},"stats":{"bytes_searched":6000000}}}"#,
        );
        assert_eq!(results.bytes_searched, 10_000_000);
        assert!((results.elapsed_secs - 0.003).abs() < f64::EPSILON);

        results.clear();
        assert_eq!(results.bytes_searched, 0, "新一轮从零开始累计");
        assert_eq!(results.elapsed_secs, 0.0);
    }
}
