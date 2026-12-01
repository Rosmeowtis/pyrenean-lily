//! 候选列表 → 分批查询：按文件大小切批、进度分母、已处理计数。
//!
//! 分批按候选文件的总字节数切：文件先从小到大排，小文件攒够 `MIN_BATCH_BYTES` 就自成一批，
//! 大文件落到后面的批。小文件批文件多、搜得快，先回来的结果能先把面板填起来；
//! 大文件批文件少、单个耗时，放到最后不会让面板一直空着。
//!
//! 每批一条查询，上一批的 end 帧到了才发下一批；进度 = 已处理 / 候选总数。

use std::mem;

/// 每批候选文件的总大小下限（100 MiB）。不低于它，rgx 每条查询的固定开销才不显眼。
pub const MIN_BATCH_BYTES: u64 = 100 * 1024 * 1024;

pub struct Plan {
    batches: std::vec::IntoIter<Vec<String>>,
    total_files: usize,
    done_files: usize,
    /// 已发出、还没结束的那批有多少个文件
    in_flight: usize,
}

impl Plan {
    pub fn new(files: Vec<String>) -> Plan {
        let sized = files
            .into_iter()
            .map(|path| {
                // 读不到大小的（权限、竞态删除）按 0 计，只是分到更早的批，不影响正确性
                let size = std::fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0);
                (path, size)
            })
            .collect();
        Plan::from_sized(sized)
    }

    pub fn from_sized(mut files: Vec<(String, u64)>) -> Plan {
        files.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(&b.0)));

        let mut batches: Vec<Vec<String>> = Vec::new();
        let mut batch: Vec<String> = Vec::new();
        let mut batch_bytes = 0u64;
        for (path, size) in files {
            batch.push(path);
            batch_bytes = batch_bytes.saturating_add(size);
            if batch_bytes >= MIN_BATCH_BYTES {
                batches.push(mem::take(&mut batch));
                batch_bytes = 0;
            }
        }
        if !batch.is_empty() {
            match batches.last_mut() {
                // 尾批不足 100MB 就并进前一批，别留一批只有几个文件的尾巴
                Some(last) if batch_bytes < MIN_BATCH_BYTES => last.extend(batch),
                _ => batches.push(batch),
            }
        }

        let total_files = batches.iter().map(Vec::len).sum();
        Plan {
            total_files,
            batches: batches.into_iter(),
            done_files: 0,
            in_flight: 0,
        }
    }

    pub fn total_files(&self) -> usize {
        self.total_files
    }

    pub fn done_files(&self) -> usize {
        self.done_files
    }

    /// 0..=1。没有候选时返回 0，由调用方另外说明「没有候选文件」。
    pub fn progress(&self) -> f32 {
        if self.total_files == 0 {
            0.0
        } else {
            self.done_files as f32 / self.total_files as f32
        }
    }

    /// 交出下一批；这批算「在途」，直到 `batch_finished()`。
    pub fn next_batch(&mut self) -> Option<Vec<String>> {
        let batch = self.batches.next()?;
        self.in_flight = batch.len();
        Some(batch)
    }

    /// 上一批的查询结束了，把它记进已处理。
    pub fn batch_finished(&mut self) {
        self.done_files += self.in_flight;
        self.in_flight = 0;
    }

    /// 没有在途的批，也没有下一批。
    pub fn finished(&self) -> bool {
        self.in_flight == 0 && self.batches.len() == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MB: u64 = 1024 * 1024;

    /// 路径里带上 `#字节数`，测试就能从文件名反查大小。
    fn named(spec: &[(&str, u64)]) -> Vec<(String, u64)> {
        spec.iter()
            .map(|(name, size)| (format!("E:/corpus/{name}#{size}"), *size))
            .collect()
    }

    fn size_of(path: &str) -> u64 {
        path.rsplit_once('#')
            .and_then(|(_, tail)| tail.parse::<u64>().ok())
            .unwrap_or(0)
    }

    /// 按顺序取完所有批，并算出每批的总字节。
    fn drain(plan: &mut Plan) -> Vec<(Vec<String>, u64)> {
        let mut out = Vec::new();
        while let Some(batch) = plan.next_batch() {
            let bytes = batch.iter().map(|path| size_of(path)).sum();
            out.push((batch, bytes));
            plan.batch_finished();
        }
        out
    }

    #[test]
    fn empty_candidate_list_has_no_batch() {
        let mut plan = Plan::from_sized(Vec::new());
        assert!(plan.finished());
        assert_eq!(plan.total_files(), 0);
        assert_eq!(plan.progress(), 0.0);
        assert!(plan.next_batch().is_none());
        plan.batch_finished();
        assert_eq!(plan.done_files(), 0);
    }

    #[test]
    fn everything_under_the_floor_goes_out_in_one_batch() {
        let files = named(&[("b.rs", 30 * MB), ("a.rs", 20 * MB), ("c.rs", 40 * MB)]);
        let mut plan = Plan::from_sized(files);
        assert_eq!(plan.total_files(), 3);

        let batches = drain(&mut plan);
        assert_eq!(batches.len(), 1, "总大小不足 100MB，一次处理完");
        assert_eq!(batches[0].1, 90 * MB);
        assert!(plan.finished());
        assert_eq!(plan.progress(), 1.0);
    }

    #[test]
    fn small_files_come_first_and_every_batch_reaches_the_floor() {
        // 1000 个 1MB 的小文件 + 3 个 200MB 的大文件：小文件先攒成前面几批，大文件落后面
        let mut spec: Vec<(String, u64)> = (0..1_000)
            .map(|i| (format!("E:/corpus/s{i:04}.rs#{MB}"), MB))
            .collect();
        for name in ["big1.zip", "big2.zip", "big3.zip"] {
            spec.push((format!("E:/corpus/{name}#{}", 200 * MB), 200 * MB));
        }

        let mut plan = Plan::from_sized(spec.clone());
        assert_eq!(plan.total_files(), 1_003);
        let batches = drain(&mut plan);

        assert!(plan.finished());
        assert_eq!(plan.progress(), 1.0);

        // 覆盖每个文件恰好一次
        let mut seen: Vec<String> = batches
            .iter()
            .flat_map(|(files, _)| files.clone())
            .collect();
        let count = seen.len();
        seen.sort();
        seen.dedup();
        assert_eq!(count, 1_003);
        assert_eq!(seen.len(), 1_003);
        let mut expected: Vec<String> = spec.into_iter().map(|(path, _)| path).collect();
        expected.sort();
        assert_eq!(seen, expected);

        // 每批都够 100MB
        for (files, bytes) in &batches {
            assert!(*bytes >= MIN_BATCH_BYTES, "批太小: {} 字节", bytes);
            assert!(!files.is_empty());
        }

        // 前面的批文件多、体积小；最后一批文件少、体积大
        let (first_files, first_bytes) = &batches[0];
        let (last_files, last_bytes) = &batches[batches.len() - 1];
        assert!(last_files.len() < first_files.len());
        assert!(first_bytes < last_bytes);

        // 升序：任何一批的第一个文件都不比上一批的最后一个更大
        let order: Vec<(u64, String)> = batches
            .iter()
            .flat_map(|(files, _)| files.iter().map(|p| (size_of(p), p.clone())))
            .collect();
        assert!(
            order.windows(2).all(|w| w[0] <= w[1]),
            "批次内和批次间都要从小到大"
        );
    }

    #[test]
    fn a_short_tail_is_merged_into_the_previous_batch() {
        // 前两个文件就凑够一批，剩下的 10MB 尾巴不该单独成批
        let files = named(&[("a", 60 * MB), ("b", 60 * MB), ("c", 10 * MB)]);
        let mut plan = Plan::from_sized(files);

        let batches = drain(&mut plan);
        assert_eq!(batches.len(), 1);
        assert_eq!(batches[0].0.len(), 3);
        assert_eq!(batches[0].1, 130 * MB);
        assert!(!batches.iter().any(|(_, bytes)| *bytes < MIN_BATCH_BYTES));
    }

    #[test]
    fn sizes_are_sorted_so_the_cheap_batches_lead() {
        let files = named(&[("huge", 300 * MB), ("tiny", MB), ("mid", 99 * MB)]);
        let mut plan = Plan::from_sized(files);
        let first = plan.next_batch().expect("至少有一批");
        assert_eq!(
            size_of(&first[0]),
            MB,
            "最小的文件排最前：第一批里装的是便宜的先搜"
        );
    }

    #[test]
    fn progress_moves_one_batch_at_a_time() {
        let spec: Vec<(String, u64)> = (0..300)
            .map(|i| (format!("E:/corpus/f{i:03}.rs"), MB))
            .collect();
        let mut plan = Plan::from_sized(spec);
        assert_eq!(plan.total_files(), 300);
        assert_eq!(plan.progress(), 0.0);

        plan.next_batch();
        assert_eq!(plan.done_files(), 0, "发出去还没回来，不算已处理");
        assert_eq!(plan.progress(), 0.0);

        plan.batch_finished();
        assert_eq!(plan.done_files(), 100);
        assert!((plan.progress() - 100.0 / 300.0).abs() < 1e-6);
        assert!(!plan.finished());

        while plan.next_batch().is_some() {
            assert!(!plan.finished(), "在途的那批还没结束");
            plan.batch_finished();
        }
        assert_eq!(plan.done_files(), 300);
        assert_eq!(plan.progress(), 1.0);
        assert!(plan.finished());
    }
}
