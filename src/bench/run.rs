// Top-level benchmark dispatcher: runs the orchestra benchmark or its internal judge child mode.

use anyhow::{Result, bail};

use super::metrics::{BenchReport, LatencyStats, ProcStats, read_host_info, write_reports};
use super::orchestra;

pub fn run(selected: Option<String>, rate: usize) -> Result<()> {
    match selected.as_deref() {
        None | Some("orch") => {}
        Some("judge") => return orchestra::run_judge(),
        Some(other) => bail!("--bench expects `orch` (or omit it), got `{other}`"),
    }
    let rate = rate.max(1);
    let mut report = orch_only_report();
    report.orchestra = Some(orchestra::run(rate)?);
    let out_dir = std::env::current_dir().unwrap_or_else(|_| std::env::temp_dir());
    write_reports(&report, &out_dir)?;
    Ok(())
}

fn orch_only_report() -> BenchReport {
    BenchReport {
        mode: "orch".to_string(),
        platform: platform_string(),
        host: read_host_info(),
        cold_start_with_server_ms: 0.0,
        cold_start_warm_server_ms: 0.0,
        total_http_requests: 0,
        wall_secs: 0.0,
        server_proc: ProcStats::default(),
        tui_proc: ProcStats::default(),
        server_cpu_ms_per_req: 0.0,
        server_daily_cpu_pct: 0.0,
        tui_cpu_ms_per_req: 0.0,
        avg_requests_per_turn: 0.0,
        tui_scroll_60fps_cpu_pct: 0.0,
        server_idle_cpu_pct: 0.0,
        tui_idle_cpu_pct: 0.0,
        concurrent_scroll: LatencyStats::default(),
        stages: Vec::new(),
        orchestra: None,
    }
}

pub(super) fn platform_string() -> String {
    if cfg!(all(target_os = "linux", target_env = "musl")) {
        format!("{}-{}-musl", std::env::consts::OS, std::env::consts::ARCH)
    } else {
        format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
    }
}
