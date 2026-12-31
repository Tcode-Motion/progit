// Typed direct-crate Tauri 2 IPC API bindings.
// Uses @tauri-apps/api/core invoke and @tauri-apps/plugin-dialog native folder picker.

import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export async function pickFolder(title = "Select Folder"): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  const selected = await open({ directory: true, multiple: false, title });
  return typeof selected === "string" ? selected : null;
}

export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  const units = ["KB", "MB", "GB", "TB"];
  let value = bytes / 1024;
  let idx = 0;
  while (value >= 1024 && idx < units.length - 1) {
    value /= 1024;
    idx++;
  }
  return `${value.toFixed(1)} ${units[idx]}`;
}

export interface DoctorCheck {
  name: string;
  status: "ok" | "warn" | "error";
  summary: string;
  detail?: string | null;
}

export interface DoctorDto {
  checks: DoctorCheck[];
  ok_count: number;
  warn_count: number;
  error_count: number;
}

export interface FolderInspection {
  path: string;
  exists: boolean;
  is_git_repo: boolean;
  has_gitignore: boolean;
  branch?: string | null;
  remote_url?: string | null;
  ignored_count: number;
  size_bytes: number;
}

export interface ProjectRecord {
  id: string;
  name: string;
  local_path: string;
  status: "active" | "archived";
  remote_url?: string | null;
  default_branch?: string | null;
  last_backup_at?: string | null;
  app_name?: string | null;
  description?: string | null;
  visibility?: string | null;
  project_group?: "main" | "archived";
  location_state?: "local" | "cloud";
  created_at: string;
  updated_at: string;
}

export interface ChangedFile {
  path: string;
  staged_status: string;
  unstaged_status: string;
  is_staged: boolean;
  is_unstaged: boolean;
  is_untracked: boolean;
  is_conflict: boolean;
}

export interface CommitSummary {
  oid: string;
  short_oid: string;
  author: string;
  date: string;
  subject: string;
}

export interface BranchInfo {
  name: string;
  is_current: boolean;
  upstream?: string | null;
  tip_short_oid: string;
}

export interface GitRemote {
  name: string;
  fetch_url: string;
  push_url: string;
}

export interface RepoStatus {
  root_path: string;
  head_oid?: string | null;
  branch?: string | null;
  detached_head: boolean;
  upstream?: string | null;
  ahead: number;
  behind: number;
  staged_count: number;
  unstaged_count: number;
  untracked_count: number;
  conflict_count: number;
  is_dirty: boolean;
  remotes: GitRemote[];
  uses_lfs: boolean;
}

export interface GhStatus {
  configured_path: string;
  resolved_path?: string | null;
  version?: string | null;
  auth_state: "authenticated" | "unauthenticated" | "unavailable" | "error";
  accounts: string[];
  detail?: string | null;
}

export interface VaultStatus {
  initialized: boolean;
  vault_dir: string;
  vault_id?: string | null;
  format_version?: number | null;
  cipher_suite?: string | null;
  key_slot_count: number;
  manifest_count: number;
  object_count: number;
}

export interface ActivityRecord {
  id: string;
  project_id?: string | null;
  operation: string;
  status: string;
  summary: string;
  started_at: string;
  finished_at: string;
}

export interface StorageSummary {
  project_id: string;
  project_name: string;
  local_path: string;
  local_size_bytes: number;
  vault_size_bytes: number;
  estimated_recoverable_bytes: number;
  vault_initialized: boolean;
  manifest_count: number;
}

export interface DeletionGateReport {
  allowed: boolean;
  blockers: string[];
  verified_backup_id?: string | null;
}

export interface GhAccountProfile {
  login: string;
  name?: string | null;
  avatar_url?: string | null;
  html_url: string;
}

export interface GhDiagnostics {
  health_state:
    | "installed_working"
    | "not_installed"
    | "cannot_execute"
    | "auth_required"
    | "check_failed";
  configured_path: string;
  resolved_path?: string | null;
  version?: string | null;
  host: string;
  protocol?: string | null;
  accounts: string[];
  profile?: GhAccountProfile | null;
  api_reachable: boolean;
  checked_at: string;
  detail?: string | null;
}

export interface ProGitConfig {
  schema_version: number;
  general: { output_format: "text" | "json"; log_level: string };
  appearance: {
    theme: "dark" | "light" | "system";
    accent: "cyan" | "blue" | "emerald" | "violet" | "amber";
    density: "comfortable" | "compact";
    reduced_motion: boolean;
  };
  workspace: {
    default_project_dir?: string | null;
    default_clone_dir?: string | null;
    default_backup_dir?: string | null;
    confirm_destructive: boolean;
    restore_last_project: boolean;
    startup_diagnostics: boolean;
    default_branch: string;
    editor_command: string;
  };
  backup: { chunk_size_mib: number };
  storage: { database_path?: string | null; cache_dir?: string | null };
  git: { binary_path: string; min_version: string };
  github: {
    gh_binary_path: string;
    use_gh_cli: boolean;
    host: string;
    default_visibility: "private" | "public";
  };
}

export interface UpdateCheckResult {
  current_version: string;
  latest_version: string;
  update_available: boolean;
  release_url: string;
  release_notes: string;
  checked_at: string;
}

export const api = {
  appInit: (force = false) => invoke<Record<string, unknown>>("app_init", { force }),
  checkForUpdate: () => invoke<UpdateCheckResult>("check_for_update"),
  getDoctor: () => invoke<DoctorDto>("get_doctor"),
  getConfigAndPaths: () => invoke<{ paths: Record<string, string>; config: ProGitConfig }>("get_config_and_paths"),
  saveConfig: (config: ProGitConfig) => invoke<ProGitConfig>("save_config", { config }),
  getGitInfo: () => invoke<Record<string, unknown>>("get_git_info"),
  getGitIdentity: () => invoke<{ name?: string | null; email?: string | null }>("get_git_identity"),
  setGitIdentity: (name: string, email: string) => invoke<void>("set_git_identity", { name, email }),
  getGithubStatus: () => invoke<GhStatus>("get_github_status"),
  getGithubDiagnostics: () => invoke<GhDiagnostics>("get_github_diagnostics"),
  githubOpenLogin: (host: string) => invoke<void>("github_open_login", { host }),
  githubLogout: (host: string) => invoke<void>("github_logout", { host }),
  openExternalUrl: (url: string) => invoke<void>("open_external_url", { url }),
  inspectFolder: (path: string) => invoke<FolderInspection>("inspect_folder", { path }),
  projectList: () => invoke<ProjectRecord[]>("project_list"),
  projectAdd: (path: string, name?: string) => invoke<ProjectRecord>("project_add", { path, name: name || null }),
  projectRename: (id: string, newName: string) => invoke<void>("project_rename", { id, newName }),
  projectRemove: (id: string) => invoke<boolean>("project_remove", { id }),
  openInExplorer: (path: string) => invoke<void>("open_in_explorer", { path }),
  gitInitRepo: (path: string, branch: string) => invoke<void>("git_init_repo", { path, branch }),
  gitRepoStatus: (path: string) => invoke<RepoStatus>("git_repo_status", { path }),
  gitChangedFiles: (path: string) => invoke<ChangedFile[]>("git_changed_files", { path }),
  gitFileDiff: (path: string, file: string, staged: boolean) => invoke<string>("git_file_diff", { path, file, staged }),
  gitStageFile: (path: string, file: string) => invoke<void>("git_stage_file", { path, file }),
  gitUnstageFile: (path: string, file: string) => invoke<void>("git_unstage_file", { path, file }),
  gitDiscardFile: (path: string, file: string) => invoke<void>("git_discard_file", { path, file }),
  gitCommit: (path: string, message: string) => invoke<string>("git_commit", { path, message }),
  gitHistory: (path: string, limit = 40) => invoke<CommitSummary[]>("git_history", { path, limit }),
  gitCommitDetail: (path: string, oid: string) => invoke<string>("git_commit_detail", { path, oid }),
  gitBranches: (path: string) => invoke<BranchInfo[]>("git_branches", { path }),
  gitCreateBranch: (path: string, name: string, checkout: boolean) => invoke<void>("git_create_branch", { path, name, checkout }),
  gitSwitchBranch: (path: string, name: string) => invoke<void>("git_switch_branch", { path, name }),
  gitDeleteBranch: (path: string, name: string) => invoke<void>("git_delete_branch", { path, name }),
  gitSync: (path: string, remote: string, action: "fetch" | "pull" | "push") =>
    invoke<Record<string, unknown>>("git_sync", { path, remote, action }),
  gitCloneAndRegister: (repoUrl: string, destination: string, name?: string) =>
    invoke<ProjectRecord>("git_clone_and_register", { repoUrl, destination, name: name || null }),
  ignoredScan: (path: string) =>
    invoke<{ root_path: string; important: { path: string; reason: string }[]; regenerable: { path: string }[]; unknown: { path: string }[] }>("ignored_scan", { path }),
  vaultStatus: (path: string) => invoke<VaultStatus>("vault_status", { path }),
  vaultInit: (path: string, passphrase: string) =>
    invoke<{ vault_id: string; vault_dir: string; cipher_suite: string; recovery_phrase: string }>("vault_init", { path, passphrase }),
  vaultVerify: (path: string, secret: string, useRecovery: boolean, backupId?: string) =>
    invoke<{ backup_id: string; ok: boolean; files_checked: number; chunks_checked: number; errors: string[] }>("vault_verify", {
      path,
      secret,
      useRecovery,
      backupId: backupId || null,
    }),
  vaultRotatePassphrase: (path: string, currentPassphrase: string, newPassphrase: string) =>
    invoke<string>("vault_rotate_passphrase", { path, currentPassphrase, newPassphrase }),
  backupCreate: (path: string, passphrase: string) =>
    invoke<{ backup_id: string; file_count: number; total_plaintext_bytes: number; chunk_count: number; warnings: string[] }>("backup_create", { path, passphrase }),
  backupRestore: (path: string, secret: string, useRecovery: boolean, dest?: string, backupId?: string) =>
    invoke<{ backup_id: string; files_restored: number; total_bytes_restored: number; restored_paths: string[] }>("backup_restore", {
      path,
      secret,
      useRecovery,
      dest: dest || null,
      backupId: backupId || null,
    }),
  storageSummary: (projectId: string) => invoke<StorageSummary>("storage_summary", { projectId }),
  deletionGateCheck: (path: string, passphrase: string) => invoke<DeletionGateReport>("deletion_gate_check", { path, passphrase }),
  workspaceKeyGenerate: () => invoke<string>("workspace_key_generate"),
  workspaceKeyLogin: (key: string) => invoke<string>("workspace_key_login", { key }),
  activityList: (limit = 50) => invoke<ActivityRecord[]>("activity_list", { limit }),
};
