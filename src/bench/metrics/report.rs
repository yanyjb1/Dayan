// Report formatting and output writers for terminal tables, Markdown, and JSON.

use std::path::Path;

use unicode_width::UnicodeWidthStr;

use super::BenchReport;
use super::types::{OrchTierReport, OrchestraReport};

const ORCH_HEADERS: [&str; 14] = [
    "Tier",
    "Roles",
    "Turns",
    "Probes",
    "Fails",
    "Wall s",
    "turn/s",
    "probe/s",
    "Srv RSS avg/peak MB",
    "Srv CPU avg/peak %",
    "Orch RSS avg/peak MB",
    "Orch CPU avg/peak %",
    "Srv thr/fd",
    "Orch thr/fd",
];

fn orch_cells(orch: &OrchestraReport) -> Vec<Vec<String>> {
    orch.tiers.iter().map(orch_row).collect()
}

fn fmt_opt_pair(a: Option<usize>, b: Option<usize>) -> String {
    match (a, b) {
        (Some(x), Some(y)) => format!("{x} / {y}"),
        _ => "—".to_string(),
    }
}

fn orch_row(tier: &OrchTierReport) -> Vec<String> {
    vec![
        tier.concurrency.to_string(),
        tier.roles.to_string(),
        tier.turns.to_string(),
        tier.probes.to_string(),
        tier.fails.to_string(),
        format!("{:.2}", tier.wall_secs),
        format!("{:.1}", tier.turns_per_sec),
        format!("{:.1}", tier.probes_per_sec),
        format!(
            "{:.1} / {:.1}",
            tier.server_proc.rss_avg_mb, tier.server_proc.rss_peak_mb
        ),
        format!(
            "{:.1} / {:.1}",
            tier.server_proc.cpu_avg_pct, tier.server_proc.cpu_peak_pct
        ),
        format!(
            "{:.1} / {:.1}",
            tier.orch_proc.rss_avg_mb, tier.orch_proc.rss_peak_mb
        ),
        format!(
            "{:.1} / {:.1}",
            tier.orch_proc.cpu_avg_pct, tier.orch_proc.cpu_peak_pct
        ),
        fmt_opt_pair(tier.server_threads_peak, tier.server_fd_peak),
        fmt_opt_pair(tier.orch_threads_peak, tier.orch_fd_peak),
    ]
}

fn render_table(headers: &[&str], rows: &[Vec<String>]) -> String {
    let cols = headers.len();
    let mut widths: Vec<usize> = headers.iter().map(|h| h.width()).collect();
    let mut numeric: Vec<bool> = vec![true; cols];
    for row in rows {
        for (i, cell) in row.iter().enumerate().take(cols) {
            widths[i] = widths[i].max(cell.width());
            numeric[i] &= cell.parse::<f64>().is_ok();
        }
    }
    let line = |cells: &[String]| -> String {
        let mut out = String::new();
        for (i, cell) in cells.iter().enumerate().take(cols) {
            if i > 0 {
                out.push_str(" │ ");
            }
            let pad = " ".repeat(widths[i].saturating_sub(cell.width()));
            if numeric[i] {
                out.push_str(&pad);
                out.push_str(cell);
            } else {
                out.push_str(cell);
                out.push_str(&pad);
            }
        }
        out
    };
    let head: Vec<String> = headers.iter().map(|h| h.to_string()).collect();
    let mut out = line(&head);
    out.push('\n');
    for (i, w) in widths.iter().enumerate() {
        if i > 0 {
            out.push_str("─┼─");
        }
        out.push_str(&"─".repeat(*w));
    }
    out.push('\n');
    for row in rows {
        out.push_str(&line(row));
        out.push('\n');
    }
    out
}

pub(crate) fn render_markdown(r: &BenchReport) -> String {
    let mut s = format!(
        "# Dayan Orchestra Benchmark Report ({} · {} cores / {:.1} GB RAM)\n\n",
        r.platform, r.host.cpu_cores, r.host.mem_gb
    );
    s.push_str(&format!("| {} |\n", ORCH_HEADERS.join(" | ")));
    let rule: Vec<&str> = ORCH_HEADERS.iter().map(|_| "---:").collect();
    s.push_str(&format!("|{}|\n", rule.join("|")));
    for row in orch_cells(&r.orchestra) {
        s.push_str(&format!("| {} |\n", row.join(" | ")));
    }
    s
}

pub(crate) fn render_terminal(r: &BenchReport) -> String {
    let mut s = format!(
        "Dayan Orchestra Benchmark ({} · {} cores / {:.1} GB RAM)\n",
        r.platform, r.host.cpu_cores, r.host.mem_gb
    );
    s.push_str(&render_table(&ORCH_HEADERS, &orch_cells(&r.orchestra)));
    s
}

pub(crate) fn write_reports(report: &BenchReport, dir: &Path) -> anyhow::Result<()> {
    let json_path = dir.join("bench_report.json");
    let md_path = dir.join("bench_report.md");
    std::fs::write(&json_path, serde_json::to_string_pretty(report)?)?;
    std::fs::write(&md_path, render_markdown(report))?;
    println!("{}", render_terminal(report));
    println!(
        "Reports saved to {} and {}",
        json_path.display(),
        md_path.display()
    );
    Ok(())
}
