// dayan — headless multi-agent simulation orchestrator and deterministic score engine.
// The module graph is a contract, and `mod architecture` below enforces it.

pub mod ansi;
pub mod baton;
pub mod bench;
pub mod cli;
pub mod git;
pub mod ipc;
pub mod platform;
pub mod server;
pub mod ui;

// The layering rules as a test: a forbidden `crate::` reference has to fail something, and it fails here.
#[cfg(test)]
mod architecture {
    use std::collections::BTreeSet;
    use std::path::{Path, PathBuf};

    const ALLOWED: &[(&str, &[&str])] = &[
        // Leaves: the standard library only.
        ("ansi", &[]),
        ("cli", &[]),
        ("platform", &[]),
        // Deterministic score engine: completely independent of server, ipc, and orchestra.
        ("baton", &[]),
        // One git call runs in a process tree of its own.
        ("git", &["platform"]),
        // The wire: contract, line and stream are vocabulary, transport and endpoint are mechanics,
        // and only the server half names the api.
        ("ipc::contract", &[]),
        ("ipc::endpoint", &[]),
        ("ipc::line", &[]),
        ("ipc::transport", &["ipc::endpoint"]),
        (
            "ipc::stream",
            &["ipc::contract", "ipc::line", "ipc::transport", "platform"],
        ),
        (
            "ipc::client",
            &[
                "ipc::contract",
                "ipc::endpoint",
                "ipc::line",
                "ipc::transport",
            ],
        ),
        (
            "ipc::server",
            &[
                "ipc::contract",
                "ipc::endpoint",
                "ipc::line",
                "ipc::stream",
                "ipc::transport",
                "server::api",
            ],
        ),
        // The backend, bottom to top.
        ("server::storage", &["platform"]),
        ("server::config", &["ipc::endpoint", "platform"]),
        (
            "server::agent",
            &[
                "ansi",
                "git",
                "ipc::contract",
                "platform",
                "server::config",
                "server::storage",
            ],
        ),
        (
            "server::api",
            &[
                "ipc::contract",
                "platform",
                "server::agent",
                "server::config",
                "server::storage",
            ],
        ),
        // The experiment front end, bottom to top.
        (
            "ui::session",
            &["ipc::client", "ipc::contract", "ipc::endpoint"],
        ),
        (
            "ui::orchestra",
            &["ipc::contract", "ipc::endpoint", "platform", "ui::session"],
        ),
        // Built-in orchestra benchmark driver.
        (
            "bench",
            &[
                "ipc::contract",
                "ipc::endpoint",
                "platform",
                "server::storage",
                "ui::orchestra",
                "ui::session",
            ],
        ),
    ];

    fn rust_files(root: &Path) -> Vec<PathBuf> {
        let mut out = Vec::new();
        let mut stack = vec![root.to_path_buf()];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir).unwrap().flatten() {
                let p = entry.path();
                if p.is_dir() {
                    stack.push(p);
                } else if p.extension().is_some_and(|e| e == "rs") {
                    if p.file_name().is_some_and(|n| n == "tests.rs") {
                        continue;
                    }
                    out.push(p);
                }
            }
        }
        out.sort();
        out
    }

    fn module_path(root: &Path, file: &Path) -> String {
        let rel = file.strip_prefix(root).unwrap_or(file);
        let mut segs: Vec<String> = rel
            .components()
            .map(|c| c.as_os_str().to_string_lossy().to_string())
            .collect();
        if let Some(last) = segs.last_mut() {
            *last = last.trim_end_matches(".rs").to_string();
        }
        if segs.last().is_some_and(|s| s == "mod") {
            segs.pop();
        }
        segs.join("::")
    }

    fn refs(src: &str) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        let mut cleaned = String::with_capacity(src.len());
        for line in src.lines() {
            if !line.trim_start().starts_with("//") {
                cleaned.push_str(line);
                cleaned.push('\n');
            }
        }
        let mut rest = cleaned.as_str();
        while let Some(pos) = rest.find("crate::") {
            let after = &rest[pos + "crate::".len()..];
            if let Some(group) = after.strip_prefix('{') {
                if let Some(close) = group.find('}') {
                    for item in group[..close].split(',') {
                        let compact: String = item.chars().filter(|c| !c.is_whitespace()).collect();
                        if !compact.is_empty() {
                            out.insert(compact);
                        }
                    }
                    rest = &group[close + 1..];
                    continue;
                }
            } else if let Some(chain) = ident_chain(after) {
                out.insert(chain);
            }
            rest = after;
        }
        out
    }

    fn ident_chain(after: &str) -> Option<String> {
        let mut chain = String::new();
        let mut rest = after;
        loop {
            let ident: String = rest
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            if ident.is_empty() {
                return Some(chain).filter(|c| !c.is_empty());
            }
            chain.push_str(&ident);
            match rest.get(ident.len()..) {
                Some(tail) if tail.starts_with("::") => {
                    chain.push_str("::");
                    rest = &tail[2..];
                }
                _ => return Some(chain),
            }
        }
    }

    fn under(path: &str, prefix: &str) -> bool {
        path == prefix || path.starts_with(&format!("{prefix}::"))
    }

    fn production_source(text: &str) -> String {
        const MARK: &str = "#[cfg(test)]";
        let mut out = String::new();
        let mut rest = text;
        loop {
            let Some(pos) = rest.find(MARK) else {
                out.push_str(rest);
                return out;
            };
            out.push_str(&rest[..pos]);
            let after = &rest[pos + MARK.len()..];
            if !after.trim_start().starts_with("mod ") {
                rest = after;
                continue;
            }
            let Some(open) = after.find('{') else {
                return out;
            };
            let mut depth = 0usize;
            let mut end = None;
            for (i, c) in after[open..].char_indices() {
                match c {
                    '{' => depth += 1,
                    '}' => {
                        depth -= 1;
                        if depth == 0 {
                            end = Some(open + i + 1);
                            break;
                        }
                    }
                    _ => {}
                }
            }
            match end {
                Some(e) => rest = &after[e..],
                None => return out,
            }
        }
    }

    fn allowed(region: &str) -> Vec<&'static str> {
        ALLOWED
            .iter()
            .filter(|(m, _)| under(region, m))
            .flat_map(|(_, a)| a.iter().copied())
            .collect()
    }

    fn region(module: &str) -> &str {
        let mut parts = module.split("::");
        let first = parts.next().unwrap_or(module);
        match (first, parts.next()) {
            ("server" | "ui" | "ipc", Some(second)) => {
                let end = first.len() + 2 + second.len();
                module.get(..end).unwrap_or(module)
            }
            _ => first,
        }
    }

    fn violations(root: &Path) -> Vec<String> {
        let mut found = Vec::new();
        for file in rust_files(root) {
            let module = module_path(root, &file);
            let here = region(&module);
            if here == "lib" || here == "main" {
                continue;
            }
            let permitted = allowed(here);
            let src = production_source(&std::fs::read_to_string(&file).unwrap());
            for target in refs(&src) {
                if region(&target) == here || permitted.iter().any(|p| under(&target, p)) {
                    continue;
                }
                found.push(format!(
                    "{}: {module} -> {target}",
                    file.strip_prefix(root).unwrap_or(&file).display()
                ));
            }
        }
        found
    }

    fn src_root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("src")
    }

    #[test]
    fn the_layer_matrix_holds() {
        let root = src_root();
        let found = violations(&root);
        assert!(
            found.is_empty(),
            "分层被打破（只允许向下依赖）：\n  {}",
            found.join("\n  ")
        );
    }

    #[test]
    fn the_baton_engine_stays_isolated() {
        let root = src_root();
        let found: Vec<String> = violations(&root)
            .into_iter()
            .filter(|v| v.starts_with("baton/"))
            .collect();
        assert!(
            found.is_empty(),
            "baton 不得依赖上层模块：\n  {}",
            found.join("\n  ")
        );
    }
}
