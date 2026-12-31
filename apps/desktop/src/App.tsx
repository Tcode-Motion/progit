import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  Activity, Archive, FolderGit2, FolderPlus, GitBranch, GitFork,
  LayoutDashboard, Lock, PanelLeftClose, PanelLeftOpen, RefreshCw,
  Settings, ShieldCheck, Sun, Moon, Trash2, ExternalLink, Download,
} from "lucide-react";
import {
  ActivityRecord, DoctorDto, FolderInspection, GhStatus, ProGitConfig, ProjectRecord,
  StorageSummary, UpdateCheckResult, VaultStatus, api, formatBytes, isTauriRuntime, pickFolder,
} from "./lib/api";
import { LaunchpadView } from "./views/LaunchpadView";
import { RepositoryView } from "./views/RepositoryView";
import { SettingsView } from "./views/SettingsView";

type Section = "launchpad" | "overview" | "projects" | "repositories" | "github" | "sync" | "backups" | "vault" | "activity" | "settings";

const NAV_ITEMS: { id: Section; label: string; icon: typeof LayoutDashboard }[] = [
  { id: "launchpad", label: "Launchpad", icon: FolderPlus },
  { id: "overview", label: "Overview", icon: LayoutDashboard },
  { id: "projects", label: "Projects", icon: FolderGit2 },
  { id: "repositories", label: "Repositories", icon: GitBranch },
  { id: "github", label: "GitHub", icon: GitFork },
  { id: "sync", label: "Sync", icon: RefreshCw },
  { id: "backups", label: "Backups", icon: Archive },
  { id: "vault", label: "Vault", icon: Lock },
  { id: "activity", label: "Activity", icon: Activity },
  { id: "settings", label: "Settings", icon: Settings },
];

export default function App() {
  const tauri = isTauriRuntime();
  const [section, setSection] = useState<Section>("launchpad");
  const [theme, setTheme] = useState<"dark" | "light">("dark");
  const [collapsed, setCollapsed] = useState(false);
  const [search, setSearch] = useState("");
  const searchRef = useRef<HTMLInputElement>(null);

  const [projects, setProjects] = useState<ProjectRecord[]>([]);
  const [activeProjectId, setActiveProjectId] = useState<string>("");
  const [doctor, setDoctor] = useState<DoctorDto | null>(null);
  const [ghStatus, setGhStatus] = useState<GhStatus | null>(null);
  const [activity, setActivity] = useState<ActivityRecord[]>([]);
  const [configInfo, setConfigInfo] = useState<ProGitConfig | null>(null);
  const [pathsInfo, setPathsInfo] = useState<Record<string, string> | null>(null);
  const [updateInfo, setUpdateInfo] = useState<UpdateCheckResult | null>(null);
  const [updateDismissed, setUpdateDismissed] = useState(false);
  const [accent, setAccent] = useState<ProGitConfig["appearance"]["accent"]>("cyan");
  const [density, setDensity] = useState<ProGitConfig["appearance"]["density"]>("comfortable");
  const [reducedMotion, setReducedMotion] = useState(false);

  const [liveOp, setLiveOp] = useState<string | null>(null);
  const [toast, setToast] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [jsonOut, setJsonOut] = useState<string | null>(null);

  // Add project / inspect state
  const [inspectPath, setInspectPath] = useState("");
  const [inspection, setInspection] = useState<FolderInspection | null>(null);
  const [aliasName, setAliasName] = useState("");
  const [initBranch, setInitBranch] = useState("main");

  // Clone state
  const [cloneUrl, setCloneUrl] = useState("");
  const [cloneDest, setCloneDest] = useState("");

  // Vault / backup / restore / storage state (cleared immediately after call)
  const [vaultStatus, setVaultStatus] = useState<VaultStatus | null>(null);
  const [storage, setStorage] = useState<StorageSummary | null>(null);
  const [secretInput, setSecretInput] = useState("");
  const [newSecretInput, setNewSecretInput] = useState("");
  const [useRecovery, setUseRecovery] = useState(false);
  const [restoreDest, setRestoreDest] = useState("");

  const activeProject = projects.find((p) => p.id === activeProjectId) ?? projects[0] ?? null;

  const notify = useCallback((msg: string) => {
    setToast(msg);
    setTimeout(() => setToast((c) => (c === msg ? null : c)), 4000);
  }, []);

  const refreshAll = useCallback(async () => {
    if (!tauri) return;
    setError(null);
    try {
      const [list, doc, gh, act, cfgBundle] = await Promise.all([
        api.projectList(),
        api.getDoctor(),
        api.getGithubStatus(),
        api.activityList(40),
        api.getConfigAndPaths(),
      ]);
      setProjects(list);
      setDoctor(doc);
      setGhStatus(gh);
      setActivity(act);
      setConfigInfo(cfgBundle.config);
      setPathsInfo(cfgBundle.paths);
      setAccent(cfgBundle.config.appearance.accent);
      setDensity(cfgBundle.config.appearance.density);
      setReducedMotion(cfgBundle.config.appearance.reduced_motion);
      if (cfgBundle.config.appearance.theme === "light" || cfgBundle.config.appearance.theme === "dark") {
        setTheme(cfgBundle.config.appearance.theme);
      } else {
        setTheme(window.matchMedia("(prefers-color-scheme: light)").matches ? "light" : "dark");
      }
      if (list.length > 0) {
        const preferred = list.find((p) => p.location_state !== "cloud" && p.status !== "archived") ?? list[0];
        setActiveProjectId((cur) => cur || preferred.id);
      }
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  }, [tauri]);

  useEffect(() => {
    document.documentElement.setAttribute("data-theme", theme);
    document.documentElement.setAttribute("data-accent", accent);
    document.documentElement.setAttribute("data-density", density);
    document.documentElement.setAttribute("data-reduced-motion", String(reducedMotion));
  }, [theme, accent, density, reducedMotion]);

  const handleSaveConfig = useCallback(async (next: ProGitConfig) => {
    setAccent(next.appearance.accent);
    setDensity(next.appearance.density);
    setReducedMotion(next.appearance.reduced_motion);
    if (next.appearance.theme === "light" || next.appearance.theme === "dark") {
      setTheme(next.appearance.theme);
    } else {
      setTheme(window.matchMedia("(prefers-color-scheme: light)").matches ? "light" : "dark");
    }
    setConfigInfo(next);
    if (!tauri) return;
    try {
      const saved = await api.saveConfig(next);
      setConfigInfo(saved);
      notify("Settings saved");
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  }, [tauri, notify]);

  useEffect(() => {
    void refreshAll();
    if (!tauri) return;
    void api.checkForUpdate().then(setUpdateInfo).catch(() => {});
    const unlisten = listen<{ operation: string; status: string; message: string }>("progit://operation", (ev) => {
      if (ev.payload.status === "running") setLiveOp(ev.payload.message);
      else setLiveOp(null);
    });
    return () => { void unlisten.then((fn) => fn()); };
  }, [tauri, refreshAll]);

  // Keyboard shortcuts (never hijack text inputs)
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const tag = (e.target as HTMLElement)?.tagName;
      const inField = tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT";
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        searchRef.current?.focus();
      } else if ((e.ctrlKey || e.metaKey) && e.key === ",") {
        e.preventDefault();
        setSection("settings");
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "r" && !inField) {
        e.preventDefault();
        void refreshAll();
      } else if ((e.ctrlKey || e.metaKey) && !inField && e.key >= "1" && e.key <= "9") {
        const target = NAV_ITEMS[Number(e.key) - 1];
        if (target) {
          e.preventDefault();
          setSection(target.id);
        }
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [refreshAll]);

  const filteredProjects = projects.filter(
    (p) => !search.trim() || p.name.toLowerCase().includes(search.toLowerCase()) || p.local_path.toLowerCase().includes(search.toLowerCase())
  );

  const handleBrowseAndInspect = async () => {
    const folder = await pickFolder("Select Existing Local Project Folder");
    if (!folder) return;
    setInspectPath(folder);
    try {
      const info = await api.inspectFolder(folder);
      setInspection(info);
      setError(null);
    } catch (e) {
      setError(String(e));
    }
  };

  return (
    <div className="desktop-frame">
      {/* Top Toolbar */}
      <header className="topbar">
        <div className="topbar-left">
          <button className="icon-btn" title="Toggle sidebar" onClick={() => setCollapsed((c) => !c)}>
            {collapsed ? <PanelLeftOpen size={17} /> : <PanelLeftClose size={17} />}
          </button>
          <div className="brand-chip">
            <img src="/progit-logo.svg" alt="ProGit" width={22} height={22} />
            <span>ProGit</span>
          </div>
          {activeProject && <span className="badge ok">{activeProject.name}</span>}
        </div>
        <div className="topbar-right">
          <input ref={searchRef} className="search-input" placeholder="Search projects… (Ctrl+K)" value={search} onChange={(e) => setSearch(e.target.value)} />
          <button className="btn" disabled={!tauri} onClick={() => void refreshAll()} title="Refresh (Ctrl+R)">
            <RefreshCw size={13} /> Refresh
          </button>
          <button className="icon-btn" title="Toggle light/dark theme" onClick={() => setTheme((t) => (t === "dark" ? "light" : "dark"))}>
            {theme === "dark" ? <Sun size={16} /> : <Moon size={16} />}
          </button>
        </div>
      </header>

      {/* Main Body */}
      <div className={`body-grid ${collapsed ? "collapsed" : ""}`}>
        <aside className="sidebar">
          <button className="btn primary" style={{ width: "100%", justifyContent: "center", marginBottom: 6 }} onClick={() => setSection("projects")}>
            <FolderPlus size={15} /> {!collapsed && "Add Project"}
          </button>
          {NAV_ITEMS.map((item) => {
            const Icon = item.icon;
            return (
              <button key={item.id} className={`nav-btn ${section === item.id ? "active" : ""}`} onClick={() => { setSection(item.id); setError(null); }}>
                <Icon size={16} /> {!collapsed && <span>{item.label}</span>}
              </button>
            );
          })}
          {!collapsed && projects.length > 0 && (
            <>
              <div className="sidebar-sep" />
              <div className="sidebar-label">Recent Projects</div>
              {projects.slice(0, 5).map((p) => (
                <button key={p.id} className={`nav-btn ${activeProject?.id === p.id ? "active" : ""}`} onClick={() => { setActiveProjectId(p.id); setSection("repositories"); }}>
                  <FolderGit2 size={14} /> <span style={{ overflow: "hidden", textOverflow: "ellipsis" }}>{p.name}</span>
                </button>
              ))}
            </>
          )}
        </aside>

        <main className="main-scroll">
          {!tauri && (
            <div className="banner warn">
              <strong>Browser Preview Mode:</strong> Native Tauri IPC is inactive in a plain browser tab. Run <code>.\dev-preview.ps1 -Mode tauri</code> to open the real desktop window connected directly to ProGit Rust crates.
            </div>
          )}
          {updateInfo?.update_available && !updateDismissed && (
            <div className="banner ok row" style={{ justifyContent: "space-between", alignItems: "center" }}>
              <span>
                <strong>New update available:</strong> ProGit v{updateInfo.current_version} → v{updateInfo.latest_version}
              </span>
              <div className="row">
                <button className="btn primary" onClick={() => void api.openExternalUrl(updateInfo.release_url)}>
                  Update / Download
                </button>
                <button className="btn" onClick={() => setUpdateDismissed(true)}>Dismiss</button>
              </div>
            </div>
          )}
          {error && (
            <div className="banner err" style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 12 }}>
              <span>{error}</span>
              <button className="btn" onClick={() => setError(null)}>Dismiss</button>
            </div>
          )}

          {section === "launchpad" && (
            <LaunchpadView
              projects={filteredProjects}
              onRefresh={refreshAll}
              onSelectProject={(p, target) => {
                setActiveProjectId(p.id);
                setSection(target);
              }}
              onCloneCloud={async (p) => {
                if (!p.remote_url) return;
                try {
                  await api.gitCloneAndRegister(p.remote_url, p.local_path, p.name);
                  notify(`Cloned ${p.name}`);
                  await refreshAll();
                } catch (e) {
                  setError(e instanceof Error ? e.message : String(e));
                }
              }}
              onOpenFolder={async (p) => {
                try {
                  await api.openInExplorer(p);
                } catch (e) {
                  setError(e instanceof Error ? e.message : String(e));
                }
              }}
            />
          )}

          {section === "overview" && (
            <section>
              <div className="page-header">
                <div><h1>Overview</h1><p>Direct local workspace, Git, GitHub, and encrypted vault status.</p></div>
                <button className="btn primary" disabled={!tauri} onClick={() => void api.appInit(false).then((r) => { setJsonOut(JSON.stringify(r, null, 2)); notify("ProGit initialized"); return refreshAll(); }).catch((e) => setError(String(e)))}>
                  Initialize ProGit
                </button>
              </div>
              <div className="grid-3">
                <div className="card"><div className="stat-label">Projects</div><div className="stat-value">{tauri ? projects.length : "—"}</div></div>
                <div className="card"><div className="stat-label">Health Checks OK</div><div className="stat-value">{doctor ? `${doctor.ok_count}/${doctor.checks.length}` : "—"}</div></div>
                <div className="card"><div className="stat-label">GitHub Auth</div><div className="stat-value" style={{ fontSize: "1.05rem" }}>{ghStatus ? ghStatus.auth_state : "—"}</div></div>
              </div>
              <div className="card">
                <strong>Quick rule: Push ≠ Backed Up.</strong>
                <p className="muted">Verify encrypted <code>.progit/</code> manifests before removing any local project folder.</p>
              </div>
            </section>
          )}

          {section === "projects" && (
            <section>
              <div className="page-header">
                <div><h1>Projects</h1><p>Add existing local folders, inspect Git state, or initialize new repositories safely.</p></div>
                <button className="btn primary" disabled={!tauri} onClick={() => void handleBrowseAndInspect()}>
                  <FolderPlus size={14} /> Browse Folder
                </button>
              </div>

              <div className="card form-grid">
                <div className="row">
                  <input style={{ flex: 1 }} placeholder="Local folder path…" value={inspectPath} onChange={(e) => setInspectPath(e.target.value)} />
                  <button className="btn" disabled={!tauri || !inspectPath.trim()} onClick={() => void api.inspectFolder(inspectPath).then(setInspection).catch((e) => setError(String(e)))}>Inspect</button>
                </div>
                {inspection && (
                  <div className="card" style={{ marginTop: 4 }}>
                    <div className="row" style={{ justifyContent: "space-between" }}>
                      <strong>{inspection.is_git_repo ? "Git Repository Detected" : "Not a Git Repository"}</strong>
                      <span className="muted">{formatBytes(inspection.size_bytes)}</span>
                    </div>
                    <p className="muted mono">{inspection.path}</p>
                    <p className="muted">Branch: {inspection.branch ?? "-"} • .gitignore: {inspection.has_gitignore ? "yes" : "no"} • Ignored: {inspection.ignored_count}</p>
                    {inspection.is_git_repo ? (
                      <div className="row">
                        <input placeholder="Optional alias name" value={aliasName} onChange={(e) => setAliasName(e.target.value)} />
                        <button className="btn primary" onClick={() => void api.projectAdd(inspection.path, aliasName || undefined).then((p) => { notify(`Registered ${p.name}`); setInspection(null); setAliasName(""); return refreshAll(); }).catch((e) => setError(String(e)))}>Register in ProGit</button>
                      </div>
                    ) : (
                      <div className="row">
                        <input placeholder="Initial branch" value={initBranch} onChange={(e) => setInitBranch(e.target.value)} />
                        <button className="btn primary" onClick={() => void api.gitInitRepo(inspection.path, initBranch).then(() => api.inspectFolder(inspection.path)).then((info) => { setInspection(info); notify("Git repository initialized"); }).catch((e) => setError(String(e)))}>Initialize Git</button>
                      </div>
                    )}
                  </div>
                )}
              </div>

              <div className="card">
                {filteredProjects.length === 0 ? <div className="empty-state">No registered projects match your filter.</div> : (
                  <table className="table">
                    <thead><tr><th>Name</th><th>Branch</th><th>Path</th><th>Actions</th></tr></thead>
                    <tbody>
                      {filteredProjects.map((p) => (
                        <tr key={p.id}>
                          <td><strong>{p.name}</strong></td>
                          <td className="mono">{p.default_branch ?? "-"}</td>
                          <td className="muted mono">{p.local_path}</td>
                          <td className="row">
                            <button className="btn" onClick={() => { setActiveProjectId(p.id); setSection("repositories"); }}>Open Repo</button>
                            <button className="icon-btn" title="Open folder" onClick={() => void api.openInExplorer(p.local_path)}><ExternalLink size={14} /></button>
                            <button className="icon-btn danger" title="Unregister (keeps local files)" onClick={() => {
                              if (window.confirm(`Unregister "${p.name}" from ProGit? Local files will NOT be deleted.`)) {
                                void api.projectRemove(p.id).then(() => { notify(`Unregistered ${p.name}`); return refreshAll(); }).catch((e) => setError(String(e)));
                              }
                            }}><Trash2 size={14} /></button>
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                )}
              </div>
            </section>
          )}

          {section === "repositories" && (
            <RepositoryView project={activeProject} onNotify={notify} onError={(m) => setError(m)} />
          )}

          {section === "github" && (
            <section>
              <div className="page-header"><div><h1>GitHub Integration</h1><p>Official GitHub CLI (`gh`) status and repository cloning.</p></div></div>
              <div className="card">
                <div className="row" style={{ justifyContent: "space-between" }}>
                  <div><strong>{ghStatus?.auth_state ?? "Unknown"}</strong><div className="muted">{ghStatus?.detail ?? "Run Refresh to inspect gh status."}</div></div>
                  <button className="btn" disabled={!tauri} onClick={() => void api.getGithubStatus().then(setGhStatus).catch((e) => setError(String(e)))}>Refresh Status</button>
                </div>
              </div>
              <div className="card form-grid">
                <strong>Clone & Register Repository</strong>
                <input placeholder="https://github.com/owner/repo.git" value={cloneUrl} onChange={(e) => setCloneUrl(e.target.value)} />
                <div className="row">
                  <input style={{ flex: 1 }} placeholder="Destination folder…" value={cloneDest} onChange={(e) => setCloneDest(e.target.value)} />
                  <button className="btn" disabled={!tauri} onClick={() => void pickFolder("Select Clone Destination").then((d) => d && setCloneDest(d))}>Browse</button>
                </div>
                <button className="btn primary" disabled={!tauri || !cloneUrl.trim() || !cloneDest.trim()} onClick={() => void api.gitCloneAndRegister(cloneUrl, cloneDest).then((p) => { notify(`Cloned & registered ${p.name}`); setCloneUrl(""); setCloneDest(""); return refreshAll(); }).catch((e) => setError(String(e)))}>
                  <Download size={14} /> Clone & Register
                </button>
              </div>
            </section>
          )}

          {section === "sync" && (
            <section>
              <div className="page-header"><div><h1>Synchronization Center</h1><p>Safe fetch, fast-forward pull, and non-force push with remote HEAD verification.</p></div></div>
              {!activeProject ? <div className="empty-state">Select a project first.</div> : (
                <div className="card">
                  <p>Active project: <strong>{activeProject.name}</strong> (<span className="mono">{activeProject.default_branch ?? "-"}</span>)</p>
                  <div className="row">
                    <button className="btn" onClick={() => void api.gitSync(activeProject.local_path, "origin", "fetch").then((r) => setJsonOut(JSON.stringify(r, null, 2))).catch((e) => setError(String(e)))}>Fetch</button>
                    <button className="btn" onClick={() => void api.gitSync(activeProject.local_path, "origin", "pull").then((r) => setJsonOut(JSON.stringify(r, null, 2))).catch((e) => setError(String(e)))}>Pull (FF-Only)</button>
                    <button className="btn primary" onClick={() => void api.gitSync(activeProject.local_path, "origin", "push").then((r) => setJsonOut(JSON.stringify(r, null, 2))).catch((e) => setError(String(e)))}>Push & Verify HEAD</button>
                  </div>
                </div>
              )}
            </section>
          )}

          {section === "backups" && (
            <section>
              <div className="page-header"><div><h1>Backups & Storage</h1><p>Encrypted ignored-file backup creation and storage reclamation checks.</p></div></div>
              {!activeProject ? <div className="empty-state">Select a project first.</div> : (
                <div className="card form-grid">
                  <label>Vault Passphrase (in-memory SecretString only)<input type="password" value={secretInput} onChange={(e) => setSecretInput(e.target.value)} autoComplete="off" /></label>
                  <div className="row">
                    <button className="btn primary" disabled={!secretInput} onClick={() => { const s = secretInput; setSecretInput(""); void api.backupCreate(activeProject.local_path, s).then((r) => { setJsonOut(JSON.stringify(r, null, 2)); notify(`Backed up ${r.file_count} file(s)`); }).catch((e) => setError(String(e))); }}>Create Encrypted Backup</button>
                    <button className="btn" onClick={() => void api.storageSummary(activeProject.id).then(setStorage).catch((e) => setError(String(e)))}>Measure Storage</button>
                    <button className="btn danger" disabled={!secretInput} onClick={() => { const s = secretInput; setSecretInput(""); void api.deletionGateCheck(activeProject.local_path, s).then((r) => setJsonOut(JSON.stringify(r, null, 2))).catch((e) => setError(String(e))); }}>Run Deletion Gate</button>
                  </div>
                  {storage && <p className="muted">Local: <strong>{formatBytes(storage.local_size_bytes)}</strong> • Vault: <strong>{formatBytes(storage.vault_size_bytes)}</strong> • Recoverable est.: <strong>{formatBytes(storage.estimated_recoverable_bytes)}</strong></p>}
                </div>
              )}
            </section>
          )}

          {section === "vault" && (
            <section>
              <div className="page-header"><div><h1>Encrypted Vault & Recovery</h1><p>XChaCha20-Poly1305 • Argon2id • 24-word BIP-39 recovery phrase.</p></div></div>
              {!activeProject ? <div className="empty-state">Select a project first.</div> : (
                <div className="card form-grid">
                  <div className="row">
                    <button className="btn" onClick={() => void api.vaultStatus(activeProject.local_path).then(setVaultStatus).catch((e) => setError(String(e)))}>Inspect Vault Status</button>
                    {vaultStatus && <span className={`badge ${vaultStatus.initialized ? "ok" : "warn"}`}>{vaultStatus.initialized ? `${vaultStatus.manifest_count} manifest(s)` : "not initialized"}</span>}
                  </div>
                  <label className="row"><input type="checkbox" checked={useRecovery} onChange={(e) => setUseRecovery(e.target.checked)} /> Use 24-word recovery phrase</label>
                  <label>{useRecovery ? "24-word Recovery Phrase" : "Vault Passphrase"}<input type="password" value={secretInput} onChange={(e) => setSecretInput(e.target.value)} autoComplete="off" /></label>
                  <label>New Passphrase (for rotation only)<input type="password" value={newSecretInput} onChange={(e) => setNewSecretInput(e.target.value)} autoComplete="off" /></label>
                  <label>Optional Restore Destination<input placeholder="Blank = project root" value={restoreDest} onChange={(e) => setRestoreDest(e.target.value)} /></label>
                  <div className="row">
                    <button className="btn" disabled={!secretInput} onClick={() => { const s = secretInput; setSecretInput(""); void api.vaultInit(activeProject.local_path, s).then((r) => setJsonOut(JSON.stringify(r, null, 2))).catch((e) => setError(String(e))); }}>Init Vault</button>
                    <button className="btn primary" disabled={!secretInput} onClick={() => { const s = secretInput; setSecretInput(""); void api.vaultVerify(activeProject.local_path, s, useRecovery).then((r) => setJsonOut(JSON.stringify(r, null, 2))).catch((e) => setError(String(e))); }}><ShieldCheck size={14} /> Verify Vault</button>
                    <button className="btn" disabled={!secretInput} onClick={() => { const s = secretInput; setSecretInput(""); void api.backupRestore(activeProject.local_path, s, useRecovery, restoreDest || undefined).then((r) => setJsonOut(JSON.stringify(r, null, 2))).catch((e) => setError(String(e))); }}>Restore</button>
                    <button className="btn" disabled={!secretInput || !newSecretInput} onClick={() => { const c = secretInput; const n = newSecretInput; setSecretInput(""); setNewSecretInput(""); void api.vaultRotatePassphrase(activeProject.local_path, c, n).then(() => notify("Passphrase rotated")).catch((e) => setError(String(e))); }}>Rotate Passphrase</button>
                  </div>
                </div>
              )}
            </section>
          )}

          {section === "activity" && (
            <section>
              <div className="page-header"><div><h1>Activity History</h1><p>Persisted non-sensitive operation log from SQLite (schema v3).</p></div></div>
              <div className="card">
                {activity.length === 0 ? <div className="empty-state small">No operations recorded yet.</div> : (
                  <table className="table">
                    <thead><tr><th>Time</th><th>Operation</th><th>Status</th><th>Summary</th></tr></thead>
                    <tbody>
                      {activity.map((a) => (
                        <tr key={a.id}><td className="muted mono">{a.finished_at}</td><td>{a.operation}</td><td><span className={`badge ${a.status === "success" ? "ok" : "err"}`}>{a.status}</span></td><td>{a.summary}</td></tr>
                      ))}
                    </tbody>
                  </table>
                )}
              </div>
            </section>
          )}

          {section === "settings" && (
            <SettingsView
              config={configInfo}
              paths={pathsInfo}
              doctor={doctor}
              onSaveConfig={handleSaveConfig}
              onRefreshDoctor={refreshAll}
              onNotify={notify}
              onError={(m) => setError(m)}
            />
          )}

          {jsonOut && (
            <div className="card">
              <div className="row" style={{ justifyContent: "space-between" }}><span className="stat-label">Result</span><button className="btn" onClick={() => setJsonOut(null)}>Clear</button></div>
              <pre className="code-block">{jsonOut}</pre>
            </div>
          )}
        </main>
      </div>

      {/* Bottom Status Bar */}
      <footer className="statusbar">
        <div className="row">
          <span className="status-item"><span className={`dot ${doctor?.checks.find((c) => c.name === "git")?.status ?? "warn"}`} /> Git</span>
          <span className="status-item"><span className={`dot ${ghStatus?.auth_state === "authenticated" ? "ok" : "warn"}`} /> GitHub: {ghStatus?.auth_state ?? "checking"}</span>
        </div>
        <div className="row">
          <span>{liveOp ?? "Ready"}</span>
        </div>
      </footer>

      {toast && <div className="toast">{toast}</div>}
    </div>
  );
}
