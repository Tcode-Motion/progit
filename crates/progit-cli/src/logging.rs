//! Structured diagnostic logging configured to write to `stderr` so `stdout`
//! remains clean for `--json` output and `pgh config path`.

use tracing_subscriber::EnvFilter;

/// Initialize global tracing subscriber with secret-safe formatting.
pub fn init_logging(verbose: bool, quiet: bool, default_level: &str) {
    let level = if quiet {
        "error"
    } else if verbose {
        "debug"
    } else {
        default_level
    };

    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(level));

    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .with_target(false)
        .without_time()
        .try_init();
}
