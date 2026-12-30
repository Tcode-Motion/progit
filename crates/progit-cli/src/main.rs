//! `progit` — CLI entrypoint for ProGit.
//!
//! Status: Phase 0 scaffold only. No commands are implemented yet; see
//! `docs/CLI_SPECIFICATION.md` and `docs/DEVELOPMENT_ROADMAP.md`.

fn main() {
    println!(
        "ProGit v{} (Phase 0 scaffold — CLI commands planned for Phase 1)",
        env!("CARGO_PKG_VERSION")
    );
}
