//! Append-only Journal：带序号、前向哈希和篡改检测的审计权威。
//!
//! - **承诺**：写入前分配连续 `seq`，读取时先完整校验哈希链再返回记录；支持 JSONL 文件持久化与 `EventSink`。
//! - **不承诺**：不做解释、策略判定或派生投影；投影消费方必须自行标注非权威。
//! - **不变量**：哈希链损坏时整读失败，绝不返回已验证前缀冒充完整日志。
mod hash;
mod store;

pub use hash::{compute_record_hash, GENESIS_HASH};
pub use store::{read_and_verify, verify_records, Journal, JournalRecord, JournalSink};
