use abi_stable::{std_types::RString, StableAbi};
use pangu_core::{EffectKind, Reversibility, RiskLevel, ToolSpec};

/// `abi_stable` 布局检查可覆盖的元数据结构；长 JSON 文档通过字符串传输避免 Rust 容器跨边界。
#[repr(C)]
#[derive(Clone, Debug, StableAbi)]
pub struct AbiToolSpec {
    pub name: RString,
    pub description: RString,
    pub parameters_json: RString,
    pub risk_code: u8,
    pub reversibility_code: u8,
    pub effects_json: RString,
    pub capabilities_json: RString,
}

impl From<ToolSpec> for AbiToolSpec {
    fn from(spec: ToolSpec) -> Self {
        Self {
            name: spec.name.into(),
            description: spec.description.into(),
            parameters_json: spec.parameters.to_string().into(),
            risk_code: match spec.risk {
                RiskLevel::ReadOnly => 0,
                RiskLevel::Reversible => 1,
                RiskLevel::NeedsHuman => 2,
                RiskLevel::Destructive => 3,
            },
            reversibility_code: match spec.reversibility {
                Reversibility::Reversible => 0,
                Reversibility::Irreversible => 1,
            },
            effects_json: serde_json::to_string(&spec.effects)
                .unwrap_or_else(|_| "[]".into())
                .into(),
            capabilities_json: serde_json::to_string(&spec.capabilities)
                .unwrap_or_else(|_| "[]".into())
                .into(),
        }
    }
}

impl TryFrom<AbiToolSpec> for ToolSpec {
    type Error = pangu_core::PanguError;
    fn try_from(value: AbiToolSpec) -> Result<Self, Self::Error> {
        Ok(Self {
            name: value.name.into_string(),
            description: value.description.into_string(),
            parameters: serde_json::from_str(value.parameters_json.as_str())?,
            risk: match value.risk_code {
                0 => RiskLevel::ReadOnly,
                1 => RiskLevel::Reversible,
                2 => RiskLevel::NeedsHuman,
                3 => RiskLevel::Destructive,
                _ => {
                    return Err(pangu_core::PanguError::AbiMismatch {
                        expected: 3,
                        found: value.risk_code as u32,
                    })
                }
            },
            effects: serde_json::from_str::<Vec<EffectKind>>(value.effects_json.as_str())?,
            reversibility: if value.reversibility_code == 0 {
                Reversibility::Reversible
            } else {
                Reversibility::Irreversible
            },
            capabilities: serde_json::from_str(value.capabilities_json.as_str())?,
        })
    }
}

#[repr(C)]
#[derive(Clone, Debug, StableAbi)]
pub struct AbiPluginModule {
    pub abi_version: u32,
    pub name: RString,
    pub abi_description: RString,
}
