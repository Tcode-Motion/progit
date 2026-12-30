//! Tauri 2 backend shell invoking the local `pgh` CLI binary with `--json`.
//! Keeps all security, Git, and vault logic inside the existing core crates.

use std::process::Command;

#[tauri::command]
fn run_pgh_json(args: Vec<String>) -> Result<String, String> {
    let output = Command::new("pgh")
        .args(&args)
        .arg("--json")
        .output()
        .map_err(|err| format!("failed launching pgh: {err}"))?;

    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![run_pgh_json])
        .run(tauri::generate_context!())
        .expect("error while running ProGit desktop application");
}
