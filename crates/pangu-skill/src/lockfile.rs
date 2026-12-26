use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const SKILL_LOCK_SCHEMA: &str = "pangu-skills-lock/1";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillLock {
    pub schema: String,
    pub package: String,
    pub files: BTreeMap<String, String>,
}

pub const LOCK_FILE_NAME: &str = ".pangu-skill.lock.json";
