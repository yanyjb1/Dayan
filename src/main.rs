// Entry point for Dayan (大衍): headless session server, multi-agent orchestra, and deterministic score engine.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use anyhow::Context;

use dayan::baton;
use dayan::cli::Cli;
use dayan::ipc::endpoint::{self, Endpoint, Kind};
use dayan::ipc::server;
use dayan::platform::proc;
use dayan::platform::time;
use dayan::server::api::Api;
use dayan::server::config::{
    Config, KEY_CONFIG_SERVER_PLATFORM_HOME, KEY_CONFIG_SERVER_PLATFORM_IPC,
    KEY_CONFIG_SERVER_PLATFORM_TIMEZONE,
};
use dayan::server::storage;
use dayan::ui::orchestra;

fn main() -> ExitCode {
    match run_main() {
        Ok(code) => code,
        Err(err) => {
            eprintln!("dayan error: {err:#}");
            ExitCode::FAILURE
        }
    }
}

fn run_main() -> anyhow::Result<ExitCode> {
    let cli = Cli::parse(std::env::args().skip(1))?;
    if let Some(dir) = cli.setup {
        let target = if dir.is_absolute() {
            dir
        } else {
            std::env::current_dir()?.join(dir)
        };
        let created = dayan::server::config::builtin::scaffold(&target)?;
        if created.is_empty() {
            println!("dayan setup: all starter files already exist in {}", target.display());
        } else {
            for path in &created {
                println!("dayan setup: wrote {}", path.display());
            }
        }
        return Ok(ExitCode::SUCCESS);
    }
    if let Some(selected) = cli.bench {
        dayan::bench::run(selected, cli.rate)?;
        return Ok(ExitCode::SUCCESS);
    }
    if let Some(argv) = cli.score_argv {
        return baton::cli::dispatch::run_argv(&argv);
    }

    let db = match &cli.db {
        Some(p) => resolve_db_path(p)?,
        None => storage::default_path(),
    };

    if cli.server {
        run_server(&db)?;
        return Ok(ExitCode::SUCCESS);
    }

    let cfg = Config::load()?;
    init_time(&cfg);
    init_home(&cfg);

    if let Some(path) = &cli.conduct {
        run_orchestra(path, &cli)?;
        return Ok(ExitCode::SUCCESS);
    }

    anyhow::bail!("no subcommand provided — see `dayan --help`")
}

fn resolve_db_path(path: &Path) -> anyhow::Result<PathBuf> {
    if path.is_absolute() {
        Ok(path.to_path_buf())
    } else {
        Ok(std::env::current_dir()?.join(path))
    }
}

fn ensure_server(file: &Path, db: &Path) -> anyhow::Result<Endpoint> {
    if let Ok(running) = endpoint::read(file) {
        return Ok(running);
    }
    spawn_server(file, db)
}

fn spawn_server(file: &Path, db: &Path) -> anyhow::Result<Endpoint> {
    if let Some(parent) = db.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("cannot create db directory {}", parent.display()))?;
    }
    let mut cmd = std::process::Command::new(std::env::current_exe()?);
    cmd.arg("--server")
        .arg("--db")
        .arg(db)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    proc::Process::spawn_detached(proc::Origin::Frontend, &mut cmd)
        .context("cannot start the server")?;
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Ok(endpoint) = endpoint::read(file) {
            return Ok(endpoint);
        }
        if Instant::now() >= deadline {
            anyhow::bail!("the server did not answer at {}", file.display());
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}

fn log_panics(dir: PathBuf) {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        use std::io::Write;
        let backtrace = std::backtrace::Backtrace::force_capture();
        let stamp = time::now_stamp();
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("dayan-server.log"))
        {
            let _ = writeln!(file, "{stamp} {info}\n{backtrace}\n");
        }
        previous(info);
    }));
}

fn run_server(db: &Path) -> anyhow::Result<()> {
    dayan::platform::mem::tune();
    if let Ok(cwd) = std::env::current_dir() {
        log_panics(cwd);
    }
    let cfg = Config::load()?;
    let Some(claim) = server::claim(db)? else {
        anyhow::bail!("another dayan owns {}", db.display());
    };
    init_time(&cfg);
    init_home(&cfg);
    let endpoint = Endpoint::for_db(db, ipc_kind(&cfg)?);
    server::run(Api::open(db.to_path_buf(), cfg)?, db, endpoint, claim)
}

fn run_orchestra(path: &Path, cli: &Cli) -> anyhow::Result<()> {
    dayan::platform::mem::tune();
    let resuming = cli.resume || cli.resume_dir.is_some();
    let out_dir = orchestra::prepare(path, cli.resume_dir.clone(), resuming)?;
    let db = match &cli.db {
        Some(p) => resolve_db_path(p)?,
        None => out_dir.join("history.db"),
    };
    let file = Endpoint::file_path(&db);
    let endpoint = ensure_server(&file, &db)?;
    orchestra::conduct(
        endpoint,
        path,
        out_dir,
        orchestra::Options {
            web: cli.web,
            resuming,
        },
    )
}

fn ipc_kind(cfg: &Config) -> anyhow::Result<Kind> {
    let name = cfg.get(KEY_CONFIG_SERVER_PLATFORM_IPC);
    Kind::from_name(name.trim()).ok_or_else(|| {
        anyhow::anyhow!(
            "config.server.platform.ipc: `{name}` is not one of {}",
            Kind::NAMES.join(", ")
        )
    })
}

fn init_time(cfg: &Config) {
    let zone = cfg.get(KEY_CONFIG_SERVER_PLATFORM_TIMEZONE);
    time::init(zone.as_deref());
}

fn init_home(cfg: &Config) {
    let named = cfg.get(KEY_CONFIG_SERVER_PLATFORM_HOME);
    let named = named
        .as_deref()
        .map(str::trim)
        .filter(|path| !path.is_empty())
        .map(PathBuf::from);
    dayan::platform::env::anchor(named);
}
