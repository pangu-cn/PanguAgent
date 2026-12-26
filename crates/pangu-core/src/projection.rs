use serde::{Deserialize, Serialize};

/// 派生产物标记。字段私有，外部只能取得 `derived: true, authoritative: false`。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectionFlags {
    derived: bool,
    authoritative: bool,
}

impl Default for ProjectionFlags {
    fn default() -> Self {
        Self::derived()
    }
}

impl ProjectionFlags {
    pub const fn derived() -> Self {
        Self {
            derived: true,
            authoritative: false,
        }
    }
    pub const fn is_derived(&self) -> bool {
        self.derived
    }
    pub const fn is_authoritative(&self) -> bool {
        self.authoritative
    }
}
