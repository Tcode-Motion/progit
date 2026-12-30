// Safe Tauri 2 IPC bridge. Never stores secrets in localStorage/sessionStorage.
// When opened standalone in a browser (Vite preview without Tauri), reports
// unavailable IPC honestly rather than inventing mock data.

interface TauriInternals {
  invoke: (cmd: string, args?: Record<string, unknown>) => Promise<string>;
}

declare global {
  interface Window {
    __TAURI_INTERNALS__?: TauriInternals;
  }
}

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && typeof window.__TAURI_INTERNALS__?.invoke === "function";
}

export async function invokePghJson<T = unknown>(
  command: string,
  args?: Record<string, unknown>
): Promise<T> {
  if (!isTauriRuntime() || !window.__TAURI_INTERNALS__) {
    throw new Error(
      "Tauri desktop runtime is not active. Launch via `dev-preview.ps1 -Mode tauri` to execute live local `pgh` commands."
    );
  }
  const raw = await window.__TAURI_INTERNALS__.invoke(command, args);
  return JSON.parse(raw) as T;
}

export interface DoctorCheck {
  name: string;
  status: "ok" | "warn" | "error";
  summary: string;
  detail?: string | null;
}

export interface DoctorReport {
  checks: DoctorCheck[];
  ok_count: number;
  warn_count: number;
  error_count: number;
}

export interface ProjectRecord {
  id: string;
  name: string;
  local_path: string;
  status: "active" | "archived";
  remote_url?: string | null;
  default_branch?: string | null;
  last_backup_at?: string | null;
  created_at: string;
  updated_at: string;
}

export interface ActivityEntry {
  id: string;
  timestamp: string;
  action: string;
  status: "success" | "error";
  summary: string;
}
