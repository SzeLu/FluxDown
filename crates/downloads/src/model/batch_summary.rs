//! 一批命令的结果汇总：成功数、失败数与**首个**错误。后完成的成功不会覆盖已有失败。

use fluxdown_protocol::RpcErrorData;

/// 批量命令（逐条创建 / 批量任务控制）的结果汇总。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct BatchSummary {
    pub(crate) succeeded: usize,
    pub(crate) failed: usize,
    pub(crate) first_error: Option<RpcErrorData>,
}

impl BatchSummary {
    pub(crate) fn record<T>(&mut self, result: &Result<T, RpcErrorData>) {
        match result {
            Ok(_) => self.succeeded += 1,
            Err(error) => {
                self.failed += 1;
                if self.first_error.is_none() {
                    self.first_error = Some(error.clone());
                }
            }
        }
    }

    /// 批量成功：`count` 条已确认。
    pub(crate) fn record_succeeded(&mut self, count: usize) {
        self.succeeded += count;
    }

    /// 批量失败：`count` 条，首个错误只记一次。
    pub(crate) fn record_failed(&mut self, count: usize, error: &RpcErrorData) {
        if count == 0 {
            return;
        }
        self.failed += count;
        if self.first_error.is_none() {
            self.first_error = Some(error.clone());
        }
    }

    pub(crate) fn has_failure(&self) -> bool {
        self.failed > 0
    }
}
