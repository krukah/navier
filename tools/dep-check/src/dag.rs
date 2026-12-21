//! The allowed internal dependency edges and the manifest scan that checks them.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

/// The workspace crate DAG, checked against the manifests under `crates/`.
///
/// [`Dag::allowed`] is the single source of truth for edges, mirroring `docs/ARCHITECTURE.md`:
/// adding a real dependency without updating it fails the test, which is the point. Because each
/// allowed set is itself a DAG, subset-conformance implies acyclicity.
pub struct Dag {
    crates: PathBuf,
}

impl Dag {
    /// The DAG over this workspace's `crates/` directory, located from this crate's manifest.
    pub fn workspace() -> Self {
        let crates = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(Path::parent)
            .expect("dep-check crate is nested two levels below the workspace root")
            .join("crates");
        Self { crates }
    }

    /// The internal crates `crate_name` may depend on; `None` for a crate missing from the table.
    /// `vitals` is foundational like `base`; `research` reads the journal via `record` and is a leaf
    /// `app` never pulls in; `tui` defines the `Venue` seam whose hyperliquid impl lives in `app`.
    #[must_use]
    pub fn allowed(crate_name: &str) -> Option<&'static [&'static str]> {
        Some(match crate_name {
            "base" => &[],
            "book" | "venue" | "vitals" => &["base"],
            "signal" => &["base", "book"],
            "record" | "oms" => &["base", "venue", "vitals"],
            "strategy" => &["base", "signal"],
            "risk" => &["base", "signal", "vitals"],
            "engine" => &["base", "venue", "book", "signal", "strategy", "risk", "oms", "vitals"],
            "hyperliquid" => &["base", "venue", "book", "vitals"],
            "sim" => &["base", "venue", "book", "signal", "strategy", "risk", "oms", "record"],
            "research" => &["base", "record"],
            "tui" => &["base", "venue"],
            "app" => &[
                "base",
                "venue",
                "book",
                "signal",
                "record",
                "strategy",
                "risk",
                "oms",
                "engine",
                "vitals",
                "sim",
                "hyperliquid",
                "tui",
            ],
            _ => return None,
        })
    }

    /// The keys under `[dependencies]` in a parsed manifest; [`Dag::check`] keeps the workspace crates.
    fn dependencies(manifest: &toml::Value) -> BTreeSet<String> {
        manifest
            .get("dependencies")
            .and_then(toml::Value::as_table)
            .map_or_default(|t| t.keys().cloned().collect())
    }

    /// Scan every crate under `crates/` and return all DAG violations: a crate missing from the
    /// allow-table, or an internal dependency outside its allowed set.
    pub fn check(&self) -> Result<(), Vec<String>> {
        let dir = self.crates();
        let mut actual: HashMap<String, BTreeSet<String>> = HashMap::new();
        let mut violations = Vec::new();

        let entries = match std::fs::read_dir(dir) {
            Ok(e) => e,
            Err(e) => return Err(vec![format!("cannot read {}: {e}", dir.display())]),
        };

        for entry in entries.flatten() {
            let manifest_path = entry.path().join("Cargo.toml");
            if !manifest_path.is_file() {
                continue;
            }
            let text = match std::fs::read_to_string(&manifest_path) {
                Ok(t) => t,
                Err(e) => {
                    violations.push(format!("cannot read {}: {e}", manifest_path.display()));
                    continue;
                }
            };
            let parsed: toml::Value = match text.parse() {
                Ok(v) => v,
                Err(e) => {
                    violations.push(format!("cannot parse {}: {e}", manifest_path.display()));
                    continue;
                }
            };
            let name = parsed
                .get("package")
                .and_then(|p| p.get("name"))
                .and_then(toml::Value::as_str)
                .unwrap_or("<unknown>")
                .to_string();
            actual.insert(name, Self::dependencies(&parsed));
        }

        let workspace = actual.keys().cloned().collect::<BTreeSet<String>>();
        for (name, deps) in &actual {
            let Some(allowed) = Self::allowed(name) else {
                violations.push(format!(
                    "crate `{name}` is not in the DAG allow-table (tools/dep-check/src/dag.rs); add it deliberately"
                ));
                continue;
            };
            let allowed = allowed.iter().copied().collect::<BTreeSet<&str>>();
            for dep in deps.intersection(&workspace) {
                if !allowed.contains(dep.as_str()) {
                    violations
                        .push(format!("`{name}` depends on `{dep}`, which violates the DAG (allowed: {allowed:?})"));
                }
            }
        }

        if violations.is_empty() { Ok(()) } else { Err(violations) }
    }

    const fn crates(&self) -> &PathBuf {
        &self.crates
    }
}
