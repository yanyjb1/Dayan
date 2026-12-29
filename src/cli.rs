// CLI argument parsing for Dayan (大衍).

use std::path::PathBuf;

pub const SCORE_SUBCOMMANDS: &[&str] = &["init", "check", "play", "fmt", "rehearsal", "explain"];

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Cli {
    // Create starter config files (`models.yaml`, `config.yaml`, `profiles/example/`) in target dir.
    pub setup: Option<PathBuf>,
    // Run the headless session server alone (--server).
    pub server: bool,
    // Conduct an orchestrator experiment file (`dayan conduct <name>.orch.yml`).
    pub conduct: Option<PathBuf>,
    // Open the built-in experiment web UI when conducting (`--web`).
    pub web: bool,
    // Resume directory for `conduct --resume <dir>`.
    pub resume_dir: Option<PathBuf>,
    // Resume the default run dir with `conduct --resume`.
    pub resume: bool,
    // Custom SQLite session database path (`--db <path>`).
    pub db: Option<PathBuf>,
    // Run the orchestra benchmark suite (`--bench [orch|judge]`).
    pub bench: Option<Option<String>>,
    // Load multiplier for `--bench` (default 1).
    pub rate: usize,
    // Forwarded raw argv for score engine subcommands (`init`, `check`, `play`, `fmt`, `rehearsal`, `explain`).
    pub score_argv: Option<Vec<String>>,
}

const USAGE: &str = "\
dayan (大衍) — multi-agent simulation orchestrator and deterministic score engine

Usage:
  dayan setup [dir]                         create starter models.yaml, config.yaml, and profiles/example/
  dayan conduct <file> [--web] [--resume [dir]] [--db <path>]
                                            conduct an experiment (<name>.orch.yml / .orchestrator.yml)
  dayan init <file.orch.yml> [--force]      generate a starter .score.yml from an experiment file
  dayan check <file.score.yml> [--enable <plugin>]... [--types]
                                            validate a deterministic score file
  dayan play <file.score.yml> [--enable <plugin>]...
                                            run a score engine over stdio JSON protocol
  dayan fmt <file.score.yml> [--to zh|en|score]
                                            format or translate a score file
  dayan rehearsal <file.score.yml> [options]
                                            rehearse a score without LLM calls
  dayan explain [--zh|--en|--score]         write score syntax reference to cwd
  dayan --server [--db <path>]              run the headless session server alone

Options:
  -h, --help          Print this help and exit
  -V, --version       Print version and exit
  --resume [dir]      With `conduct`: resume a paused run
  --db <path>         Use a separate SQLite database (default for `conduct`: runs/<name>/history.db)
  --web               With `conduct`: serve a local web UI for watching and human turns
  --bench [orch]      Run the built-in orchestra performance benchmark
  --rate <n>          With `--bench`: integer load multiplier (default 1)
  --licenses          Print the bundled third-party licenses and exit";

const LICENSE: &str = include_str!("../LICENSE");
const THIRD_PARTY: &str = include_str!("../docs/THIRD_PARTY_LICENSES.txt");

impl Cli {
    pub fn parse<I: IntoIterator<Item = String>>(args: I) -> anyhow::Result<Self> {
        let all: Vec<String> = args.into_iter().collect();
        if let Some(first) = all.first()
            && SCORE_SUBCOMMANDS.contains(&first.as_str())
        {
            let mut argv = Vec::with_capacity(all.len() + 1);
            argv.push("dayan".to_string());
            argv.extend(all);
            return Ok(Cli {
                score_argv: Some(argv),
                ..Default::default()
            });
        }

        let mut cli = Cli::default();
        let mut it = all.into_iter().peekable();
        if it.peek().is_none() {
            println!("{USAGE}");
            std::process::exit(0);
        }
        while let Some(a) = it.next() {
            match a.as_str() {
                "-h" | "--help" => {
                    println!("{USAGE}");
                    std::process::exit(0);
                }
                "-V" | "--version" => {
                    match option_env!("DAYAN_GIT_HASH") {
                        Some(hash) => println!("dayan {}+{hash}", env!("CARGO_PKG_VERSION")),
                        None => println!("dayan {}", env!("CARGO_PKG_VERSION")),
                    }
                    std::process::exit(0);
                }
                "--licenses" => {
                    println!("dayan is licensed under the Apache License 2.0.\n");
                    println!("{LICENSE}\n");
                    println!("{THIRD_PARTY}");
                    std::process::exit(0);
                }
                "--server" => cli.server = true,
                "--resume" => {
                    cli.resume = true;
                    if cli.conduct.is_some()
                        && it.peek().is_some_and(|next| !next.starts_with('-'))
                        && let Some(dir) = it.next()
                    {
                        cli.resume_dir = Some(PathBuf::from(dir));
                    }
                }
                "--web" => cli.web = true,
                "--bench" => {
                    cli.bench = Some(cli.bench.take().flatten());
                    if it.peek().is_some_and(|next| !next.starts_with('-')) {
                        cli.bench = Some(Some(it.next().unwrap()));
                    }
                }
                "--rate" => {
                    let v = it
                        .next()
                        .ok_or_else(|| anyhow::anyhow!("--rate needs a value: --rate <n>"))?;
                    let n = v.parse::<usize>().map_err(|_| {
                        anyhow::anyhow!("--rate expects a positive integer, got `{v}`")
                    })?;
                    if n == 0 {
                        anyhow::bail!("--rate must be at least 1, got `{v}`");
                    }
                    cli.rate = n;
                }
                "--db" => {
                    let v = it
                        .next()
                        .ok_or_else(|| anyhow::anyhow!("--db needs a file path: --db <path>"))?;
                    cli.db = Some(PathBuf::from(v));
                }
                "setup" => {
                    let dir = if it.peek().is_some_and(|next| !next.starts_with('-')) {
                        PathBuf::from(it.next().unwrap())
                    } else {
                        PathBuf::from(".")
                    };
                    cli.setup = Some(dir);
                }
                "conduct" => {
                    let v = it.next().ok_or_else(|| {
                        anyhow::anyhow!(
                            "conduct needs an experiment file: dayan conduct <name>.orch.yml"
                        )
                    })?;
                    cli.conduct = Some(PathBuf::from(v));
                }
                other => anyhow::bail!("unknown argument `{other}` — see `dayan --help`"),
            }
        }
        if cli.rate == 0 {
            cli.rate = 1;
        }
        Ok(cli)
    }
}
