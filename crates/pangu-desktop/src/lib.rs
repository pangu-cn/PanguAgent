//! 桌面端状态与 L4 审批模型：拒绝 / 允许一次，无“全部允许”。
//!
//! - **承诺**：关闭窗口与超时 fail closed；`DesktopApprovalHandler` 每次调用生成独立请求 ID 与 oneshot 通道。
//! - **不承诺**：默认编译不启动 GUI；`gui` feature 才链接 eframe；界面不提供任何绕过 L1–L4 的执行按钮。
//! - **不变量**：外部调用者只能提交 `PromptResolution`（不能伪造 `NotRequired` 绕过审批），每个请求最多解析一次。
use async_trait::async_trait;
use pangu_agent::{ApprovalHandler, ApprovalOutcome, ApprovalRequest};
use pangu_interface::PromptResolution;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::oneshot;

struct PendingPrompt {
    request: ApprovalRequest,
    sender: oneshot::Sender<ApprovalOutcome>,
}

#[derive(Default)]
pub struct DesktopApprovalBroker {
    pending: Mutex<BTreeMap<String, PendingPrompt>>,
}
pub struct DesktopApprovalHandler {
    pub broker: Arc<DesktopApprovalBroker>,
    pub timeout: Duration,
}

impl DesktopApprovalBroker {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }
    pub fn pending_requests(&self) -> Vec<(String, ApprovalRequest)> {
        self.pending
            .lock()
            .map(|m| {
                m.iter()
                    .map(|(id, p)| (id.clone(), p.request.clone()))
                    .collect()
            })
            .unwrap_or_default()
    }
    pub fn resolve(&self, request_id: &str, resolution: PromptResolution) -> bool {
        let pending = self
            .pending
            .lock()
            .ok()
            .and_then(|mut map| map.remove(request_id));
        if let Some(pending) = pending {
            return pending.sender.send(resolution.into_outcome()).is_ok();
        }
        false
    }
}

#[async_trait]
impl ApprovalHandler for DesktopApprovalHandler {
    async fn approve(&self, request: &ApprovalRequest) -> ApprovalOutcome {
        let id = modal_id();
        let (tx, rx) = oneshot::channel();
        if let Ok(mut map) = self.broker.pending.lock() {
            map.insert(
                id.clone(),
                PendingPrompt {
                    request: request.clone(),
                    sender: tx,
                },
            );
        } else {
            return ApprovalOutcome::NoAnswer;
        }
        let result = tokio::time::timeout(self.timeout, rx).await;
        if let Ok(mut map) = self.broker.pending.lock() {
            map.remove(&id);
        }
        match result {
            Ok(Ok(outcome))
                if matches!(outcome, ApprovalOutcome::Approved | ApprovalOutcome::Denied) =>
            {
                outcome
            }
            Ok(Ok(_)) => ApprovalOutcome::Denied,
            Ok(Err(_)) => ApprovalOutcome::NoAnswer,
            Err(_) => ApprovalOutcome::TimedOut,
        }
    }
}

fn modal_id() -> String {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    format!("modal-{n}")
}
