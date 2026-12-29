// Background per-PID RSS, CPU, thread, and FD sampling thread for orchestra benchmarks.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use super::sys::{read_cpu_ticks, read_fd_count, read_rss_mb, read_threads, ticks_per_sec};
use super::types::ProcStats;

// External cluster sampler for one orchestra tier: monitors isolated server and conduct subprocesses.
#[derive(Default)]
pub(crate) struct ClusterStats {
    pub server: ProcStats,
    pub orch: ProcStats,
    pub server_threads_peak: Option<usize>,
    pub server_fd_peak: Option<usize>,
    pub orch_threads_peak: Option<usize>,
    pub orch_fd_peak: Option<usize>,
}

pub(crate) struct ClusterSampler {
    stop: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<ClusterStats>>,
}

impl ClusterSampler {
    pub fn start(server_pid: u32, orch_pid: u32) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let handle = std::thread::Builder::new()
            .name("bench-orch-sampler".to_string())
            .spawn(move || {
                let mut server = ProcAcc::default();
                let mut orch = ProcAcc::default();
                let now = Instant::now();
                server.sample(server_pid, now);
                orch.sample(orch_pid, now);
                while !flag.load(Ordering::Acquire) {
                    std::thread::sleep(Duration::from_millis(100));
                    let now = Instant::now();
                    server.sample(server_pid, now);
                    orch.sample(orch_pid, now);
                }
                ClusterStats {
                    server: server.summarize(server_pid),
                    orch: orch.summarize(orch_pid),
                    server_threads_peak: server.threads_peak,
                    server_fd_peak: server.fd_peak,
                    orch_threads_peak: orch.threads_peak,
                    orch_fd_peak: orch.fd_peak,
                }
            })
            .ok();
        Self { stop, handle }
    }

    pub fn finish(mut self) -> ClusterStats {
        self.stop.store(true, Ordering::Release);
        self.handle
            .take()
            .and_then(|h| h.join().ok())
            .unwrap_or_default()
    }
}

#[derive(Default)]
struct ProcAcc {
    rss: Vec<f64>,
    cpu: Vec<f64>,
    threads_peak: Option<usize>,
    fd_peak: Option<usize>,
    start_ticks: Option<u64>,
    prev_ticks: Option<u64>,
    prev_at: Option<Instant>,
}

impl ProcAcc {
    fn sample(&mut self, pid: u32, now: Instant) {
        if let Some(mb) = read_rss_mb(pid) {
            self.rss.push(mb);
        }
        if let Some(threads) = read_threads(pid) {
            self.threads_peak = Some(self.threads_peak.unwrap_or(0).max(threads));
        }
        if let Some(fds) = read_fd_count(pid) {
            self.fd_peak = Some(self.fd_peak.unwrap_or(0).max(fds));
        }
        let ticks = read_cpu_ticks(pid);
        if self.start_ticks.is_none() {
            self.start_ticks = ticks;
        }
        if let (Some(a), Some(b), Some(prev_at)) = (self.prev_ticks, ticks, self.prev_at) {
            let dt = now.duration_since(prev_at).as_secs_f64().max(0.001);
            self.cpu
                .push((b.saturating_sub(a) as f64 / ticks_per_sec() / dt) * 100.0);
        }
        if ticks.is_some() {
            self.prev_ticks = ticks;
            self.prev_at = Some(now);
        }
    }

    fn summarize(&self, pid: u32) -> ProcStats {
        let end = read_cpu_ticks(pid).or(self.prev_ticks).or(self.start_ticks);
        let cpu_total_ms = match (self.start_ticks, end) {
            (Some(a), Some(b)) => (b.saturating_sub(a) as f64 / ticks_per_sec()) * 1000.0,
            _ => 0.0,
        };
        summarize_proc(&self.rss, &self.cpu, cpu_total_ms)
    }
}

fn summarize_proc(rss: &[f64], cpu: &[f64], cpu_total_ms: f64) -> ProcStats {
    let avg = |v: &[f64]| {
        if v.is_empty() {
            0.0
        } else {
            v.iter().sum::<f64>() / v.len() as f64
        }
    };
    let peak = |v: &[f64]| v.iter().copied().fold(0.0_f64, f64::max);
    ProcStats {
        samples: rss.len().max(cpu.len()),
        rss_avg_mb: avg(rss),
        rss_peak_mb: peak(rss),
        cpu_avg_pct: avg(cpu),
        cpu_peak_pct: peak(cpu),
        cpu_total_ms,
    }
}
