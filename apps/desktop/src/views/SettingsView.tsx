import { useCallback, useEffect, useState } from "react";
import {
  BookOpen,
  CheckCircle2,
  Copy,
  ExternalLink,
  FolderOpen,
  GitBranch,
  HardDrive,
  Info,
  LogIn,
  LogOut,
  Palette,
  RefreshCw,
  Shield,
  Sliders,
  Stethoscope,
  UserCheck,
} from "lucide-react";
import {
  DoctorDto,
  GhDiagnostics,
  ProGitConfig,
  api,
  isTauriRuntime,
  pickFolder,
} from "../lib/api";

type SettingsTab =
  | "general"
  | "appearance"
  | "git"
  | "github"
  | "storage"
  | "security"
  | "diagnostics"
  | "guide"
  | "about";

const TABS: { id: SettingsTab; label: string; icon: typeof Sliders }[] = [
  { id: "general", label: "General", icon: Sliders },
  { id: "appearance", label: "Appearance", icon: Palette },
  { id: "git", label: "Git", icon: GitBranch },
  { id: "github", label: "GitHub & Account", icon: UserCheck },
  { id: "storage", label: "Storage & Backups", icon: HardDrive },
  { id: "security", label: "Security & Privacy", icon: Shield },
  { id: "diagnostics", label: "Diagnostics", icon: Stethoscope },
  { id: "guide", label: "User Guide", icon: BookOpen },
  { id: "about", label: "About", icon: Info },
];

const ACCENTS: { id: ProGitConfig["appearance"]["accent"]; label: string; swatch: string }[] = [
  { id: "cyan", label: "Cyan", swatch: "#38bdf8" },
  { id: "blue", label: "Blue", swatch: "#3b82f6" },
  { id: "emerald", label: "Emerald", swatch: "#34d399" },
  { id: "violet", label: "Violet", swatch: "#a78bfa" },
  { id: "amber", label: "Amber", swatch: "#fbbf24" },
];

function stateLabel(state: GhDiagnostics["health_state"]): { text: string; cls: string } {
  switch (state) {
    case "installed_working":
      return { text: "Installed & Working", cls: "ok" };
    case "auth_required":
      return { text: "Authentication Required", cls: "warn" };
    case "not_installed":
      return { text: "Not Installed", cls: "err" };
    case "cannot_execute":
      return { text: "Installed — Cannot Execute", cls: "err" };
    case "check_failed":
      return { text: "Check Failed", cls: "err" };
  }
}

export function SettingsView({
  config,
  paths,
  doctor,
  onSaveConfig,
  onRefreshDoctor,
  onNotify,
  onError,
}: {
  config: ProGitConfig | null;
  paths: Record<string, string> | null;
  doctor: DoctorDto | null;
  onSaveConfig: (next: ProGitConfig) => Promise<void>;
  onRefreshDoctor: () => Promise<void>;
  onNotify: (msg: string) => void;
  onError: (msg: string) => void;
}) {
  const tauri = isTauriRuntime();
  const [tab, setTab] = useState<SettingsTab>("github");
  const [draft, setDraft] = useState<ProGitConfig | null>(config);
  const [ghDiag, setGhDiag] = useState<GhDiagnostics | null>(null);
  const [gitInfo, setGitInfo] = useState<Record<string, unknown> | null>(null);
  const [gitName, setGitName] = useState("");
  const [gitEmail, setGitEmail] = useState("");
  const [updateResult, setUpdateResult] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    setDraft(config);
  }, [config]);

  const refreshGithub = useCallback(async () => {
    if (!tauri) return;
    setBusy(true);
    try {
      const diag = await api.getGithubDiagnostics();
      setGhDiag(diag);
    } catch (e) {
      onError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  }, [tauri, onError]);

  const refreshGit = useCallback(async () => {
    if (!tauri) return;
    try {
      const [info, ident] = await Promise.all([api.getGitInfo(), api.getGitIdentity()]);
      setGitInfo(info);
      setGitName(ident.name ?? "");
      setGitEmail(ident.email ?? "");
    } catch (e) {
      onError(e instanceof Error ? e.message : String(e));
    }
  }, [tauri, onError]);

  useEffect(() => {
    if (tab === "github" && !ghDiag) void refreshGithub();
    if (tab === "git" && !gitInfo) void refreshGit();
  }, [tab, ghDiag, gitInfo, refreshGithub, refreshGit]);

  const copyRedactedReport = async () => {
    const lines = [
      "ProGit Desktop — Redacted Diagnostic Report",
      `Generated: ${new Date().toISOString()}`,
      `Runtime: ${tauri ? "Tauri Desktop" : "Vite Browser Preview"}`,
      "",
      ...(doctor
        ? doctor.checks.map((c) => `[${c.status.toUpperCase()}] ${c.name}: ${c.summary}`)
        : ["No doctor run available."]),
      "",
      ghDiag
        ? `[GH] state=${ghDiag.health_state} host=${ghDiag.host} api_reachable=${ghDiag.api_reachable} version=${ghDiag.version ?? "none"}`
        : "[GH] not checked yet",
    ];
    await navigator.clipboard.writeText(lines.join("\n"));
    onNotify("Copied redacted diagnostic report");
  };

  const badge = ghDiag ? stateLabel(ghDiag.health_state) : null;

  return (
    <div className="settings-layout">
      <aside className="settings-nav">
        {TABS.map((t) => {
          const Icon = t.icon;
          return (
            <button
              key={t.id}
              className={`nav-btn ${tab === t.id ? "active" : ""}`}
              onClick={() => setTab(t.id)}
            >
              <Icon size={15} />
              <span>{t.label}</span>
            </button>
          );
        })}
      </aside>

      <div className="settings-body">
        {tab === "github" && (
          <section>
            <div className="page-header">
              <div>
                <h1>GitHub CLI & Account</h1>
                <p>Real executable discovery, live authentication check, and official `gh` account controls.</p>
              </div>
              <button className="btn" disabled={!tauri || busy} onClick={() => void refreshGithub()}>
                <RefreshCw size={13} /> Refresh Status
              </button>
            </div>

            {!tauri ? (
              <div className="card">
                <p className="muted">
                  Launch the native desktop window (<code>.\dev-preview.ps1 -Mode tauri</code>) to inspect live <code>gh</code> status and authenticated GitHub account details.
                </p>
              </div>
            ) : !ghDiag ? (
              <div className="card"><p className="muted">{busy ? "Checking GitHub CLI and API connectivity…" : "Click Refresh Status to run live checks."}</p></div>
            ) : (
              <>
                <div className="card">
                  <div className="row" style={{ justifyContent: "space-between", alignItems: "center" }}>
                    <div className="row" style={{ gap: 12 }}>
                      {ghDiag.profile?.avatar_url && (
                        <img
                          src={ghDiag.profile.avatar_url}
                          alt={ghDiag.profile.login}
                          width={44}
                          height={44}
                          style={{ borderRadius: "50%", border: "1px solid var(--border)" }}
                        />
                      )}
                      <div>
                        <div className="row" style={{ gap: 8 }}>
                          <strong style={{ fontSize: "1.05rem" }}>
                            {ghDiag.profile?.name ?? ghDiag.profile?.login ?? "No active GitHub profile"}
                          </strong>
                          {badge && <span className={`badge ${badge.cls}`}>{badge.text}</span>}
                        </div>
                        <div className="muted">
                          {ghDiag.profile ? `@${ghDiag.profile.login} • ` : ""}
                          Host: {ghDiag.host}
                          {ghDiag.protocol ? ` • Protocol: ${ghDiag.protocol}` : ""}
                        </div>
                      </div>
                    </div>
                  </div>

                  <div className="row" style={{ marginTop: 14 }}>
                    <button
                      className="btn primary"
                      disabled={busy}
                      onClick={() => void api.githubOpenLogin(ghDiag.host).then(() => onNotify("Opened official gh web login window")).catch((e) => onError(String(e)))}
                    >
                      <LogIn size={14} /> {ghDiag.profile ? "Reconnect / Switch Account" : "Connect GitHub Account"}
                    </button>
                    <button className="btn" disabled={busy} onClick={() => void refreshGithub()}>
                      <CheckCircle2 size={14} /> Test Connection
                    </button>
                    {ghDiag.profile && (
                      <>
                        <button
                          className="btn"
                          onClick={() => void api.openExternalUrl(ghDiag.profile!.html_url)}
                        >
                          <ExternalLink size={14} /> Open Profile
                        </button>
                        <button
                          className="btn danger"
                          disabled={busy}
                          onClick={() => {
                            if (window.confirm(`Disconnect GitHub account on ${ghDiag.host}? Your local Git repositories will NOT be affected.`)) {
                              void api.githubLogout(ghDiag.host).then(() => { onNotify("Disconnected GitHub account"); return refreshGithub(); }).catch((e) => onError(String(e)));
                            }
                          }}
                        >
                          <LogOut size={14} /> Disconnect Account
                        </button>
                      </>
                    )}
                    <button
                      className="btn"
                      onClick={() => void api.openExternalUrl("https://cli.github.com/manual/")}
                    >
                      <ExternalLink size={14} /> gh Docs
                    </button>
                  </div>
                </div>

                <div className="card">
                  <div className="pane-header" style={{ paddingLeft: 0 }}>GitHub CLI Diagnostics</div>
                  <table className="table">
                    <tbody>
                      <tr><td className="muted">Installed version</td><td className="mono">{ghDiag.version ?? "Not installed"}</td></tr>
                      <tr><td className="muted">Executable path</td><td className="mono">{ghDiag.resolved_path ?? "Not found"}</td></tr>
                      <tr><td className="muted">API connectivity</td><td><span className={`badge ${ghDiag.api_reachable ? "ok" : "err"}`}>{ghDiag.api_reachable ? "Verified" : "Unreachable / Auth Failed"}</span></td></tr>
                      <tr><td className="muted">Accounts detected</td><td className="mono">{ghDiag.accounts.length > 0 ? ghDiag.accounts.join(", ") : "None"}</td></tr>
                      <tr><td className="muted">Last checked</td><td className="mono">{ghDiag.checked_at}</td></tr>
                      <tr><td className="muted">Detail</td><td>{ghDiag.detail ?? "-"}</td></tr>
                    </tbody>
                  </table>
                </div>
              </>
            )}
          </section>
        )}

        {tab === "appearance" && draft && (
          <section>
            <div className="page-header"><div><h1>Appearance</h1><p>Persisted immediately to `config.toml` across restarts.</p></div></div>
            <div className="card form-grid">
              <label>
                Theme
                <select
                  value={draft.appearance.theme}
                  onChange={(e) => {
                    const next = { ...draft, appearance: { ...draft.appearance, theme: e.target.value as ProGitConfig["appearance"]["theme"] } };
                    setDraft(next);
                    void onSaveConfig(next);
                  }}
                >
                  <option value="dark">Dark</option>
                  <option value="light">Light</option>
                  <option value="system">System</option>
                </select>
              </label>

              <label>
                Accent Color
                <div className="row">
                  {ACCENTS.map((a) => (
                    <button
                      key={a.id}
                      className={`btn ${draft.appearance.accent === a.id ? "primary" : ""}`}
                      onClick={() => {
                        const next = { ...draft, appearance: { ...draft.appearance, accent: a.id } };
                        setDraft(next);
                        void onSaveConfig(next);
                      }}
                    >
                      <span className="dot" style={{ background: a.swatch }} /> {a.label}
                    </button>
                  ))}
                </div>
              </label>

              <label>
                UI Density
                <select
                  value={draft.appearance.density}
                  onChange={(e) => {
                    const next = { ...draft, appearance: { ...draft.appearance, density: e.target.value as ProGitConfig["appearance"]["density"] } };
                    setDraft(next);
                    void onSaveConfig(next);
                  }}
                >
                  <option value="comfortable">Comfortable</option>
                  <option value="compact">Compact</option>
                </select>
              </label>

              <label className="row" style={{ flexDirection: "row" }}>
                <input
                  type="checkbox"
                  checked={draft.appearance.reduced_motion}
                  onChange={(e) => {
                    const next = { ...draft, appearance: { ...draft.appearance, reduced_motion: e.target.checked } };
                    setDraft(next);
                    void onSaveConfig(next);
                  }}
                />
                Reduce motion & transitions
              </label>
            </div>
          </section>
        )}

        {tab === "general" && draft && (
          <section>
            <div className="page-header"><div><h1>General</h1><p>Default workspace directories and safety confirmations.</p></div></div>
            <div className="card form-grid">
              <label>
                Default Project Directory
                <div className="row">
                  <input style={{ flex: 1 }} value={draft.workspace.default_project_dir ?? ""} onChange={(e) => setDraft({ ...draft, workspace: { ...draft.workspace, default_project_dir: e.target.value || null } })} />
                  <button className="btn" disabled={!tauri} onClick={() => void pickFolder("Default Project Directory").then((d) => d && setDraft({ ...draft, workspace: { ...draft.workspace, default_project_dir: d } }))}><FolderOpen size={14} /></button>
                </div>
              </label>
              <label>
                Default Clone Directory
                <div className="row">
                  <input style={{ flex: 1 }} value={draft.workspace.default_clone_dir ?? ""} onChange={(e) => setDraft({ ...draft, workspace: { ...draft.workspace, default_clone_dir: e.target.value || null } })} />
                  <button className="btn" disabled={!tauri} onClick={() => void pickFolder("Default Clone Directory").then((d) => d && setDraft({ ...draft, workspace: { ...draft.workspace, default_clone_dir: d } }))}><FolderOpen size={14} /></button>
                </div>
              </label>
              <label>
                Editor Command
                <input value={draft.workspace.editor_command} onChange={(e) => setDraft({ ...draft, workspace: { ...draft.workspace, editor_command: e.target.value } })} />
              </label>
              <label className="row" style={{ flexDirection: "row" }}>
                <input type="checkbox" checked={draft.workspace.confirm_destructive} onChange={(e) => setDraft({ ...draft, workspace: { ...draft.workspace, confirm_destructive: e.target.checked } })} />
                Always confirm destructive operations
              </label>
              <label className="row" style={{ flexDirection: "row" }}>
                <input type="checkbox" checked={draft.workspace.startup_diagnostics} onChange={(e) => setDraft({ ...draft, workspace: { ...draft.workspace, startup_diagnostics: e.target.checked } })} />
                Run environment diagnostics on startup
              </label>
              <button className="btn primary" disabled={!tauri} onClick={() => void onSaveConfig(draft)}>Save General Settings</button>
            </div>
          </section>
        )}

        {tab === "git" && (
          <section>
            <div className="page-header">
              <div><h1>Git</h1><p>Official Git executable diagnostics and global identity.</p></div>
              <button className="btn" disabled={!tauri} onClick={() => void refreshGit()}><RefreshCw size={13} /> Refresh</button>
            </div>
            {gitInfo && (
              <div className="card">
                <table className="table">
                  <tbody>
                    <tr><td className="muted">Version</td><td className="mono">{String(gitInfo.raw_version ?? "-")}</td></tr>
                    <tr><td className="muted">Executable path</td><td className="mono">{String(gitInfo.resolved_path ?? "-")}</td></tr>
                    <tr><td className="muted">Git LFS</td><td className="mono">{String(gitInfo.lfs_version ?? "Not detected")}</td></tr>
                  </tbody>
                </table>
              </div>
            )}
            <div className="card form-grid">
              <strong>Global Git Identity</strong>
              <label>user.name<input value={gitName} onChange={(e) => setGitName(e.target.value)} placeholder="Your Name" /></label>
              <label>user.email<input value={gitEmail} onChange={(e) => setGitEmail(e.target.value)} placeholder="you@example.com" /></label>
              <button
                className="btn primary"
                disabled={!tauri || !gitName.trim() || !gitEmail.trim()}
                onClick={() => {
                  if (window.confirm(`Update global Git identity to "${gitName} <${gitEmail}>"?`)) {
                    void api.setGitIdentity(gitName, gitEmail).then(() => onNotify("Updated global Git identity")).catch((e) => onError(String(e)));
                  }
                }}
              >
                Save Global Identity
              </button>
            </div>
          </section>
        )}

        {tab === "storage" && draft && (
          <section>
            <div className="page-header"><div><h1>Storage & Backups</h1><p>Local paths and safe encrypted backup chunk size (1–64 MiB).</p></div></div>
            <div className="card form-grid">
              <label>
                Backup Chunk Size (MiB, safe range 1–64)
                <input
                  type="number"
                  min={1}
                  max={64}
                  value={draft.backup.chunk_size_mib}
                  onChange={(e) => setDraft({ ...draft, backup: { chunk_size_mib: Number(e.target.value) } })}
                />
              </label>
              {paths && (
                <table className="table">
                  <tbody>
                    <tr><td className="muted">Config file</td><td className="mono">{paths.config_file}</td></tr>
                    <tr><td className="muted">SQLite database</td><td className="mono">{paths.database_file}</td></tr>
                    <tr><td className="muted">Cache dir</td><td className="mono">{paths.cache_dir}</td></tr>
                  </tbody>
                </table>
              )}
              <button className="btn primary" disabled={!tauri} onClick={() => void onSaveConfig(draft)}>Save Backup Preferences</button>
            </div>
          </section>
        )}

        {tab === "security" && (
          <section>
            <div className="page-header"><div><h1>Security & Privacy</h1><p>Core cryptographic guarantees (cannot be weakened).</p></div></div>
            <div className="card">
              <table className="table">
                <tbody>
                  <tr><td className="muted">AEAD Cipher</td><td className="mono">XChaCha20-Poly1305 (192-bit CSPRNG nonce)</td></tr>
                  <tr><td className="muted">Key Derivation</td><td className="mono">Argon2id (64 MiB memory, 3 iterations, 1 lane)</td></tr>
                  <tr><td className="muted">Recovery Credential</td><td className="mono">24-word BIP-39 mnemonic (never saved to disk)</td></tr>
                  <tr><td className="muted">Secret Transport</td><td>In-memory <code>SecretString</code> only; zeroized on drop</td></tr>
                  <tr><td className="muted">Unsafe Rust</td><td className="badge ok">Forbidden workspace-wide</td></tr>
                </tbody>
              </table>
            </div>
          </section>
        )}

        {tab === "diagnostics" && (
          <section>
            <div className="page-header">
              <div><h1>Diagnostics</h1><p>Live system, Git, GitHub CLI, SQLite, and configuration health.</p></div>
              <div className="row">
                <button className="btn" onClick={() => void copyRedactedReport()}><Copy size={13} /> Copy Redacted Report</button>
                <button className="btn primary" disabled={!tauri} onClick={() => void onRefreshDoctor()}><RefreshCw size={13} /> Refresh All</button>
              </div>
            </div>
            <div className="card">
              {!doctor ? <p className="muted">No diagnostic snapshot yet.</p> : (
                <table className="table">
                  <thead><tr><th>Check</th><th>Status</th><th>Summary</th><th>Detail</th></tr></thead>
                  <tbody>
                    {doctor.checks.map((c) => (
                      <tr key={c.name}>
                        <td className="mono">{c.name}</td>
                        <td><span className={`badge ${c.status}`}>{c.status.toUpperCase()}</span></td>
                        <td>{c.summary}</td>
                        <td className="muted mono">{c.detail ?? ""}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              )}
            </div>
          </section>
        )}

        {tab === "guide" && (
          <section>
            <div className="page-header">
              <div><h1>ProGit User Guide</h1><p>Short walkthrough, CLI examples, and safety rules built right into the app.</p></div>
            </div>
            <div className="card">
              <strong>1. First-Time Setup</strong>
              <p className="muted">Open <strong>Overview → Initialize ProGit</strong> or run <code>pgh init</code> and <code>pgh doctor</code>. Check <strong>Settings → GitHub &amp; Account</strong> to verify your official <code>gh</code> connection.</p>
            </div>
            <div className="card">
              <strong>2. Add &amp; Manage a Project</strong>
              <p className="muted">Open <strong>Projects → Browse Folder</strong>. ProGit inspects the folder without modifying it. Register existing Git repos or initialize Git on a new folder.</p>
            </div>
            <div className="card">
              <strong>3. Stage, Diff, Commit &amp; Sync</strong>
              <p className="muted">Use <strong>Repositories</strong> for GitHub Desktop–style file status, unified diffs, commits, and safe branch switching. Use <strong>Sync</strong> for fetch, fast-forward pull, and non-force push.</p>
            </div>
            <div className="card">
              <strong>4. Encrypted Backup &amp; Recovery</strong>
              <p className="muted">In <strong>Vault</strong>, initialize <code>.progit/</code> and store your <strong>24-word BIP-39 recovery phrase offline</strong>. In <strong>Backups</strong>, encrypt important ignored files (e.g., <code>.env</code>) and run <strong>Verify Vault</strong> before freeing local disk space.</p>
            </div>
            <div className="card">
              <strong>5. CLI Equivalent Examples (<code>pgh</code>)</strong>
              <pre className="code-block">{`pgh guide                         # Full terminal guide\npgh doctor                        # System & auth health check\npgh project add . --name my-app   # Register repo\npgh sync my-app --push            # Push & verify remote HEAD\npgh vault init my-app             # Initialize encrypted vault\npgh backup my-app                 # Encrypt ignored files\npgh vault verify my-app           # Check AEAD + SHA-256\npgh restore my-app --recovery     # Recover with 24-word phrase`}</pre>
            </div>
            <div className="card">
              <strong>Keyboard Shortcuts</strong>
              <p className="muted"><code>Ctrl+K</code> Search • <code>Ctrl+,</code> Settings • <code>Ctrl+1..9</code> Sections • <code>Ctrl+R</code> Refresh</p>
            </div>
          </section>
        )}

        {tab === "about" && (
          <section>
            <div className="page-header"><div><h1>About ProGit</h1><p>GitHub-powered Project Storage, Backup & Workspace Manager.</p></div></div>
            <div className="card row" style={{ gap: 16 }}>
              <img src="/progit-logo.svg" alt="ProGit Swiss Constellation Logo" width={56} height={56} style={{ borderRadius: 12 }} />
              <div>
                <h2 style={{ margin: 0 }}>ProGit Desktop v0.1.0</h2>
                <p className="muted" style={{ margin: "4px 0" }}>Official CLI: <code>pgh</code> • Dual-licensed MIT OR Apache-2.0</p>
                <div className="row" style={{ marginTop: 8 }}>
                  <button
                    className="btn primary"
                    disabled={!tauri || busy}
                    onClick={() => {
                      setBusy(true);
                      void api.checkForUpdate()
                        .then((u) => {
                          if (u.update_available) {
                            setUpdateResult(`Update available: v${u.current_version} -> v${u.latest_version}`);
                            void api.openExternalUrl(u.release_url);
                          } else {
                            setUpdateResult(`Up to date (v${u.current_version})`);
                          }
                        })
                        .catch((e) => onError(String(e)))
                        .finally(() => setBusy(false));
                    }}
                  >
                    <RefreshCw size={14} /> Check for Updates
                  </button>
                  <button className="btn" onClick={() => void api.openExternalUrl("https://github.com/Tcode-Motion/progit")}>
                    <ExternalLink size={14} /> Open Repository
                  </button>
                </div>
                {updateResult && <p className="muted" style={{ marginTop: 8 }}>{updateResult}</p>}
              </div>
            </div>
          </section>
        )}
      </div>
    </div>
  );
}
