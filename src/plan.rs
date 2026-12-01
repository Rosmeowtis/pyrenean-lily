//! 候选列表 → 分批查询：进度分母、每批文件数、已处理计数。
//!
//! 每批一条查询，上一批的 end 帧到了才发下一批；进度 = 已处理 / 候选总数。

/// 每批文件数：目标约 10 批。批次越多，rgx 每条查询的固定开销叠得越多
/// （实测大目录 42 批时多付 30%，6 批时 4%），所以批数压在 10 上下。
pub fn batch_size(total: usize) -> usize {
    total.div_ceil(10).max(200)
}

pub struct Plan {
    batches: std::vec::IntoIter<Vec<String>>,
    total_files: usize,
    done_files: usize,
    /// 已发出、还没结束的那批有多少个文件
    in_flight: usize,
}

impl Plan {
    pub fn new(files: Vec<String>) -> Plan {
        let size = batch_size(files.len());
        let mut remaining = files.into_iter();
        let mut batches = Vec::new();
        loop {
            let batch: Vec<String> = remaining.by_ref().take(size).collect();
            if batch.is_empty() {
                break;
            }
            batches.push(batch);
        }
        Plan {
            total_files: batches.iter().map(Vec::len).sum(),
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

    fn files(count: usize) -> Vec<String> {
        (0..count).map(|i| format!("E:/corpus/f{i}.rs")).collect()
    }

    #[test]
    fn batch_size_targets_ten_batches_but_never_tiny_ones() {
        assert_eq!(batch_size(0), 200);
        assert_eq!(batch_size(50), 200, "小目录不切碎");
        assert_eq!(batch_size(2001), 201);
        assert_eq!(batch_size(10_000), 1_000);
        assert_eq!(batch_size(41_478), 4_148);
    }

    #[test]
    fn batches_cover_every_candidate_exactly_once() {
        let candidates = files(1_234);
        let size = batch_size(candidates.len());
        let mut plan = Plan::new(candidates.clone());
        assert_eq!(plan.total_files(), 1_234);

        let mut seen: Vec<String> = Vec::new();
        while let Some(batch) = plan.next_batch() {
            assert!(!batch.is_empty());
            assert!(batch.len() <= size);
            assert!(!plan.finished(), "在途的那批还没结束");
            seen.extend(batch);
            plan.batch_finished();
        }

        assert!(plan.finished());
        assert_eq!(seen, candidates);
        assert_eq!(plan.progress(), 1.0);
    }

    #[test]
    fn progress_moves_one_batch_at_a_time() {
        let mut plan = Plan::new(files(1_000)); // 200 一批，共 5 批
        assert_eq!(plan.progress(), 0.0);

        plan.next_batch();
        assert_eq!(plan.done_files(), 0, "发出去还没回来，不算已处理");
        assert_eq!(plan.progress(), 0.0);

        plan.batch_finished();
        assert_eq!(plan.done_files(), 200);
        assert!((plan.progress() - 0.2).abs() < 1e-6);

        while plan.next_batch().is_some() {
            assert!(!plan.finished());
            plan.batch_finished();
        }
        assert_eq!(plan.done_files(), 1_000);
        assert_eq!(plan.progress(), 1.0);
    }

    #[test]
    fn no_candidates_means_nothing_to_send() {
        let mut plan = Plan::new(Vec::new());
        assert!(plan.finished());
        assert_eq!(plan.total_files(), 0);
        assert_eq!(plan.progress(), 0.0);
        assert!(plan.next_batch().is_none());
        plan.batch_finished();
        assert_eq!(plan.done_files(), 0);
    }
}
