//! Enforces the navier crate DAG (CONVENTIONS §0, ARCHITECTURE "Dependency DAG").
//!
//! The dependency graph is acyclic, rooted at `navier-core`, and venue-agnostic above
//! `navier-hyperliquid`. `cargo-deny` cannot check internal layering, so this crate
//! parses each member manifest and asserts that every crate's `navier-*` dependencies
//! are a subset of what the DAG permits. Run via the `dag` integration test.
//!
//! The single source of truth for allowed edges is [`allowed_internal_deps`]; adding a
//! real dependency to a crate without updating that table is a test failure, which is
//! the point.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

/// The set of `navier-*` crates a given crate is permitted to depend on. Returns `None`
/// for an unknown crate name (itself a failure the caller reports). This mirrors the
/// crate table in `docs/ARCHITECTURE.md`.
pub fn allowed_internal_deps(crate_name: &str) -> Option<&'static [&'static str]> {
    Some(match crate_name {
        "navier-core" => &[],
        "navier-book" => &["navier-core"],
        "navier-venue" => &["navier-core"],
        "navier-signal" => &["navier-core", "navier-book"],
        "navier-record" => &["navier-core", "navier-venue"],
        "navier-strategy" => &["navier-core", "navier-signal"],
        "navier-risk" => &["navier-core", "navier-signal"],
        "navier-oms" => &["navier-core", "navier-venue"],
        "navier-engine" => &[
            "navier-core",
            "navier-venue",
            "navier-book",
            "navier-signal",
            "navier-strategy",
            "navier-risk",
            "navier-oms",
        ],
        "navier-hyperliquid" => &["navier-core", "navier-venue", "navier-book"],
        "navier-sim" => &[
            "navier-core",
            "navier-venue",
            "navier-book",
            "navier-signal",
            "navier-strategy",
            "navier-risk",
            "navier-oms",
            "navier-record",
        ],
        "navier-app" => &[
            "navier-core",
            "navier-venue",
            "navier-book",
            "navier-signal",
            "navier-record",
            "navier-strategy",
            "navier-risk",
            "navier-oms",
            "navier-engine",
            "navier-sim",
            "navier-hyperliquid",
        ],
        _ => return None,
    })
}

/// Absolute path to the workspace `crates/` directory, derived from this crate's
/// compile-time manifest location (`tools/navier-dep-check`).
pub fn crates_dir() -> PathBuf {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent() // tools/
        .and_then(Path::parent) // workspace root
        .expect("dep-check crate is nested two levels below the workspace root")
        .join("crates")
}

/// The `navier-*` keys under `[dependencies]` in a parsed manifest.
fn internal_deps(manifest: &toml::Value) -> BTreeSet<String> {
    manifest
        .get("dependencies")
        .and_then(toml::Value::as_table)
        .map(|t| {
            t.keys()
                .filter(|k| k.starts_with("navier-"))
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

/// Scan every crate under `crates/` and return all DAG violations (empty = clean).
///
/// Violations: a crate not present in the allowed-deps table, or a crate whose actual
/// `navier-*` dependencies are not a subset of its allowed set (which subsumes the
/// "only `navier-app` may name `navier-hyperliquid`" and "strategy reaches only core +
/// signal" rules). Because each crate's allowed set is itself a DAG, subset-conformance
/// implies acyclicity.
pub fn check() -> Result<(), Vec<String>> {
    let dir = crates_dir();
    let mut actual: HashMap<String, BTreeSet<String>> = HashMap::new();
    let mut violations = Vec::new();

    let entries = match std::fs::read_dir(&dir) {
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
        actual.insert(name, internal_deps(&parsed));
    }

    for (name, deps) in &actual {
        let Some(allowed) = allowed_internal_deps(name) else {
            violations.push(format!(
                "crate `{name}` is not in the DAG allow-table (tools/navier-dep-check/src/lib.rs); add it deliberately"
            ));
            continue;
        };
        let allowed: BTreeSet<&str> = allowed.iter().copied().collect();
        for dep in deps {
            if !allowed.contains(dep.as_str()) {
                violations.push(format!(
                    "`{name}` depends on `{dep}`, which violates the DAG (allowed: {allowed:?})"
                ));
            }
        }
    }

    if violations.is_empty() {
        Ok(())
    } else {
        Err(violations)
    }
}
