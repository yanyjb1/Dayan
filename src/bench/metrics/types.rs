// Serializable orchestra benchmark report and process summary structures.

use serde::{Deserialize, Serialize};

use super::sys::HostInfo;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(crate) struct ProcStats {
    pub samples: usize,
    pub rss_avg_mb: f64,
    pub rss_peak_mb: f64,
    pub cpu_avg_pct: f64,
    pub cpu_peak_pct: f64,
    pub cpu_total_ms: f64,
}

// One orchestra concurrency tier: throughput plus server/orchestra occupancy.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(crate) struct OrchTierReport {
    pub concurrency: usize,
    pub roles: usize,
    pub turns: usize,
    pub probes: usize,
    pub fails: usize,
    pub wall_secs: f64,
    pub turns_per_sec: f64,
    pub probes_per_sec: f64,
    pub server_proc: ProcStats,
    pub orch_proc: ProcStats,
    pub server_threads_peak: Option<usize>,
    pub server_fd_peak: Option<usize>,
    pub orch_threads_peak: Option<usize>,
    pub orch_fd_peak: Option<usize>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(crate) struct OrchestraReport {
    pub tiers: Vec<OrchTierReport>,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct BenchReport {
    pub mode: String,
    pub platform: String,
    pub host: HostInfo,
    pub orchestra: OrchestraReport,
}
