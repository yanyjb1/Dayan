// Top-level benchmark dispatcher: runs the orchestra benchmark or its internal judge child mode.

use anyhow::{Result, bail};

use super::metrics::{BenchReport, read_host_info, write_reports};
use super::orchestra;

pub fn run(selected: Option<String>, rate: usize) -> Result<()> {
    match selected.as_deref() {
        None | Some("orch") => {}
        Some("judge") => return orchestra::run_judge(),
        Some(other) => bail!("--bench expects `orch` (or omit it), got `{other}`"),
    }
    let rate = rate.max(1);
    let report = BenchReport {
        mode: "orch".to_string(),
        platform: platform_string(),
        host: read_host_info(),
        orchestra: orchestra::run(rate)?,
    };
    let out_dir = std::env::current_dir().unwrap_or_else(|_| std::env::temp_dir());
    write_reports(&report, &out_dir)?;
    Ok(())
}

pub(super) fn platform_string() -> String {
    if cfg!(all(target_os = "linux", target_env = "musl")) {
        format!("{}-{}-musl", std::env::consts::OS, std::env::consts::ARCH)
    } else {
        format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
    }
}
