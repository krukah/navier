//! Architecture gate (Gate 0 → 1, item 2): the workspace dependency graph must stay
//! acyclic and layered. A direct `hyperliquid` edge anywhere but `app`,
//! or a `strategy` edge to venue/oms/risk, fails the build here.

#[test]
fn workspace_respects_the_dependency_dag() {
    if let Err(violations) = dep_check::check() {
        panic!(
            "navier dependency-direction violations ({}):\n  - {}",
            violations.len(),
            violations.join("\n  - ")
        );
    }
}
