import { useMemo, useState } from "react";
import { Cloud, FolderOpen, HardDrive, KeyRound, RefreshCw, ShieldAlert } from "lucide-react";
import { api, type ProjectRecord } from "../lib/api";

interface Props {
  projects: ProjectRecord[];
  onRefresh: () => Promise<void>;
  onSelectProject: (project: ProjectRecord, target: "repositories" | "sync" | "backups" | "vault") => void;
  onCloneCloud: (project: ProjectRecord) => Promise<void>;
  onOpenFolder: (path: string) => Promise<void>;
}

type Filter = "all" | "local" | "cloud" | "archived";

function cleanDesc(raw: string): string {
  return raw.replace(/ΓÇö|ΓÇô/g, "—").replace(/ΓÇª/g, "…");
}

function parentFolder(localPath: string): string {
  const cleaned = localPath.replace(/^\\\\\?\\/, "");
  const idx = Math.max(cleaned.lastIndexOf("\\"), cleaned.lastIndexOf("/"));
  return idx > 0 ? cleaned.slice(0, idx) : "Other";
}

export function LaunchpadView({
  projects,
  onRefresh,
  onSelectProject,
  onCloneCloud,
  onOpenFolder,
}: Props) {
  const [filter, setFilter] = useState<Filter>("all");
  const [busyId, setBusyId] = useState<string | null>(null);
  const [wsKey, setWsKey] = useState("");
  const [wsBusy, setWsBusy] = useState(false);
  const [wsMsg, setWsMsg] = useState<string | null>(null);

  const counts = useMemo(() => {
    let local = 0;
    let cloud = 0;
    let archived = 0;
    for (const p of projects) {
      if (p.project_group === "archived") archived++;
      if (p.location_state === "cloud" || p.status === "archived") cloud++;
      else local++;
    }
    return { all: projects.length, local, cloud, archived };
  }, [projects]);

  const grouped = useMemo(() => {
    const visible = projects.filter((p) => {
      const isCloud = p.location_state === "cloud" || p.status === "archived";
      if (filter === "local") return !isCloud;
      if (filter === "cloud") return isCloud;
      if (filter === "archived") return p.project_group === "archived";
      return true;
    });
    const map = new Map<string, ProjectRecord[]>();
    for (const p of visible) {
      const folder = parentFolder(p.local_path);
      const list = map.get(folder) ?? [];
      list.push(p);
      map.set(folder, list);
    }
    return Array.from(map.entries()).sort(([a], [b]) => a.localeCompare(b));
  }, [projects, filter]);

  return (
    <div className="panel">
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", flexWrap: "wrap", gap: 12 }}>
        <div>
          <h2 style={{ margin: 0 }}>Workspace Launchpad</h2>
          <p className="muted" style={{ margin: "4px 0 0" }}>
            Grouped by folder with live backup status — encrypted vaults push to hidden <code>refs/progit/vault</code>.
          </p>
        </div>
        <button className="btn" onClick={() => void onRefresh()}>
          <RefreshCw size={14} /> Refresh
        </button>
      </div>

      <div className="card" style={{ marginTop: 12, padding: 12, display: "flex", gap: 8, alignItems: "center", flexWrap: "wrap" }}>
        <KeyRound size={16} />
        <input
          type="password"
          style={{ flex: 1, minWidth: 240 }}
          placeholder="Optional (new PC only): paste 64-char key — CLI & GUI already auto-sync on this PC"
          value={wsKey}
          onChange={(e) => setWsKey(e.target.value)}
        />
        <button
          className="btn primary"
          disabled={wsBusy || wsKey.trim().length !== 64}
          onClick={async () => {
            setWsBusy(true);
            setWsMsg(null);
            try {
              const res = await api.workspaceKeyLogin(wsKey.trim());
              setWsKey(""); // Clear secret from React state immediately.
              setWsMsg(res);
              await onRefresh();
            } catch (e) {
              setWsMsg(e instanceof Error ? e.message : String(e));
            } finally {
              setWsBusy(false);
            }
          }}
        >
          {wsBusy ? "Syncing…" : "Connect & Sync"}
        </button>
        {wsMsg && <span className="muted" style={{ width: "100%", fontSize: 12 }}>{wsMsg}</span>}
      </div>

      <div style={{ display: "flex", gap: 8, marginTop: 14, marginBottom: 14, flexWrap: "wrap" }}>
        {(
          [
            ["all", `All (${counts.all})`],
            ["local", `Local (${counts.local})`],
            ["cloud", `Cloud (${counts.cloud})`],
            ["archived", `Archived (${counts.archived})`],
          ] as [Filter, string][]
        ).map(([key, label]) => (
          <button
            key={key}
            className={filter === key ? "btn primary" : "btn"}
            onClick={() => setFilter(key)}
          >
            {label}
          </button>
        ))}
      </div>

      {grouped.length === 0 ? (
        <div className="card" style={{ padding: 20 }}>
          <div style={{ display: "flex", alignItems: "center", gap: 8, marginBottom: 6 }}>
            <ShieldAlert size={16} />
            <strong>No projects in this view yet.</strong>
          </div>
          <p className="muted" style={{ margin: 0 }}>
            Add a local folder from <strong>Projects</strong>, or import your existing{" "}
            <code>projects_registry.json</code> via <code>pgh import-registry &lt;file&gt;</code>.
          </p>
        </div>
      ) : (
        <div style={{ display: "grid", gap: 18 }}>
          {grouped.map(([folder, items]) => (
            <div key={folder} style={{ display: "grid", gap: 8 }}>
              <div className="muted" style={{ fontSize: 12, fontWeight: 600 }}>
                FOLDER: {folder} ({items.length})
              </div>
              {items.map((p) => {
                const isCloud = p.location_state === "cloud" || p.status === "archived";
                const vis = (p.visibility ?? "private").toUpperCase();
                const hasBackup = Boolean(p.last_backup_at);
                return (
                  <div
                    key={p.id}
                    className="card"
                    style={{
                      display: "flex",
                      justifyContent: "space-between",
                      alignItems: "center",
                      gap: 12,
                      flexWrap: "wrap",
                      padding: "12px 14px",
                    }}
                  >
                    <div style={{ minWidth: 220, flex: 1 }}>
                      <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
                        <span className={isCloud ? "badge warn" : "badge ok"} style={{ display: "inline-flex", alignItems: "center", gap: 4 }}>
                          {isCloud ? <Cloud size={12} /> : <HardDrive size={12} />}
                          {isCloud ? "CLOUD" : "LOCAL"}
                        </span>
                        <span className={hasBackup ? "badge ok" : "badge err"}>
                          {hasBackup ? "BK:OK" : "NO BK"}
                        </span>
                        <span className="badge">{vis}</span>
                        <strong>{p.app_name || p.name}</strong>
                        {p.app_name && p.app_name !== p.name && (
                          <span className="muted" style={{ fontSize: 12 }}>({p.name})</span>
                        )}
                      </div>
                      <div className="muted" style={{ fontSize: 12, marginTop: 4 }}>
                        {cleanDesc(p.description || p.local_path)}
                      </div>
                    </div>

                    <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
                      {isCloud ? (
                        <button
                          className="btn primary"
                          disabled={busyId === p.id || !p.remote_url}
                          onClick={async () => {
                            setBusyId(p.id);
                            try {
                              await onCloneCloud(p);
                            } finally {
                              setBusyId(null);
                            }
                          }}
                        >
                          {busyId === p.id ? "Cloning..." : "Clone"}
                        </button>
                      ) : (
                        <>
                          <button className="btn" onClick={() => void onOpenFolder(p.local_path)}>
                            <FolderOpen size={14} /> Open
                          </button>
                          <button className="btn" onClick={() => onSelectProject(p, "sync")}>
                            Sync
                          </button>
                          <button className="btn primary" onClick={() => onSelectProject(p, "backups")}>
                            Backup / Offload
                          </button>
                        </>
                      )}
                    </div>
                  </div>
                );
              })}
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
