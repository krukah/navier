//! Enforces the navier crate DAG (CONVENTIONS §0, ARCHITECTURE "Dependency DAG").
//!
//! The dependency graph is acyclic, rooted at `base`, and venue-agnostic above
//! `hyperliquid`. `cargo-deny` cannot check internal layering, so this crate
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
        "base" => &[],
        "book" => &["base"],
        "venue" => &["base"],
        // `vitals` is a foundational infra crate (like `base`): the observability foundation,
        // depending only on `base` (CONVENTIONS §5, docs/OBSERVABILITY.md). It is permitted as a
        // dependency of any control-plane / emitter crate below — broad but acyclic.
        "vitals" => &["base"],
        "signal" => &["base", "book"],
        "record" => &["base", "venue", "vitals"],
        "strategy" => &["base", "signal"],
        "risk" => &["base", "signal", "vitals"],
        "oms" => &["base", "venue", "vitals"],
        "engine" => &[
            "base", "venue", "book", "signal", "strategy", "risk", "oms", "vitals",
        ],
        "hyperliquid" => &["base", "venue", "book", "vitals"],
        "sim" => &[
            "base", "venue", "book", "signal", "strategy", "risk", "oms", "record",
        ],
        // Offline research/calibration leaf. Reads the journal via `record` directly (record
        // fields are all `base` types), never depends on `hyperliquid`, and is not depended on
        // by `app` — so the DAG stays acyclic and the live binary never pulls in research's
        // heavy columnar/DB deps.
        "research" => &["base", "record"],
        // Interactive cockpit UI. Generic over the `Venue` seam it defines; the hyperliquid-backed
        // impl lives in `app`, so `tui` itself never depends on `hyperliquid` (CONVENTIONS §2). Uses
        // only `base` vocabulary + `venue` error/seam types.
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

/// Absolute path to the workspace `crates/` directory, derived from this crate's
/// compile-time manifest location (`tools/dep-check`).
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
/// "only `app` may name `hyperliquid`" and "strategy reaches only core +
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
                "crate `{name}` is not in the DAG allow-table (tools/dep-check/src/lib.rs); add it deliberately"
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
