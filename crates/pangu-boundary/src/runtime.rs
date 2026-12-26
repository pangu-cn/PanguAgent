use crate::ExecutionRuntime;
use pangu_core::PanguError;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RuntimeProbe {
    pub runtime: ExecutionRuntime,
    pub available: bool,
    pub os_isolated: bool,
    pub detail: String,
}

pub fn probe_runtime(
    runtime: ExecutionRuntime,
    program_hint: Option<&str>,
) -> Result<RuntimeProbe, PanguError> {
    match runtime {
        ExecutionRuntime::Local => Ok(RuntimeProbe {
            runtime,
            available: true,
            os_isolated: false,
            detail: "application L1-L4 gates only; no OS isolation".into(),
        }),
        ExecutionRuntime::Firecracker => Err(PanguError::Unavailable(
            "firecracker is intentionally unavailable".into(),
        )),
        ExecutionRuntime::Auto => {
            for candidate in [ExecutionRuntime::Gvisor, ExecutionRuntime::Oci] {
                if let Ok(p) = probe_runtime(candidate, program_hint) {
                    if p.available {
                        return Ok(RuntimeProbe {
                            runtime: ExecutionRuntime::Auto,
                            detail: format!(
                                "auto selected {}: {}",
                                candidate_name(candidate),
                                p.detail
                            ),
                            ..p
                        });
                    }
                }
            }
            Err(PanguError::Unavailable(
                "auto runtime found no verified boundary (firecracker intentionally unavailable)"
                    .into(),
            ))
        }
        ExecutionRuntime::Oci | ExecutionRuntime::Gvisor => {
            let bin = program_hint.unwrap_or(if runtime == ExecutionRuntime::Oci {
                "docker"
            } else {
                "runsc"
            });
            let found = binary_on_path(bin);
            if !found {
                return Err(PanguError::Unavailable(format!(
                    "declared runtime {runtime:?} missing executable {bin}; refusing host fallback"
                )));
            }
            Ok(RuntimeProbe {
                runtime,
                available: true,
                os_isolated: true,
                detail: format!("executable {bin} present; launch probe required before run"),
            })
        }
    }
}

fn candidate_name(r: ExecutionRuntime) -> &'static str {
    match r {
        ExecutionRuntime::Oci => "oci",
        ExecutionRuntime::Gvisor => "gvisor",
        _ => "runtime",
    }
}
fn binary_on_path(bin: &str) -> bool {
    std::env::var_os("PATH")
        .map(|paths| {
            std::env::split_paths(&paths)
                .any(|p| p.join(bin).is_file() || p.join(format!("{bin}.exe")).is_file())
        })
        .unwrap_or(false)
}
