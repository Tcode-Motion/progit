import { useMemo, useState } from "react";
import { Cloud, FolderOpen, HardDrive, RefreshCw, ShieldAlert } from "lucide-react";
import type { ProjectRecord } from "../lib/api";

interface Props {
  projects: ProjectRecord[];
  onRefresh: () => Promise<void>;
  onSelectProject: (project: ProjectRecord, target: "repositories" | "sync" | "backups" | "vault") => void;
  onCloneCloud: (project: ProjectRecord) => Promise<void>;
  onOpenFolder: (path: string) => Promise<void>;
}

type Filter = "all" | "local" | "cloud" | "archived";

export function LaunchpadView({
  projects,
  onRefresh,
  onSelectProject,
  onCloneCloud,
  onOpenFolder,
}: Props) {
  const [filter, setFilter] = useState<Filter>("all");
  const [busyId, setBusyId] = useState<string | null>(null);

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

  const visible = useMemo(() => {
    return projects.filter((p) => {
      const isCloud = p.location_state === "cloud" || p.status === "archived";
      if (filter === "local") return !isCloud;
      if (filter === "cloud") return isCloud;
      if (filter === "archived") return p.project_group === "archived";
      return true;
    });
  }, [projects, filter]);

  return (
    <div className="panel">
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", flexWrap: "wrap", gap: 12 }}>
        <div>
          <h2 style={{ margin: 0 }}>Workspace Launchpad</h2>
          <p className="muted" style={{ margin: "4px 0 0" }}>
            One screen for all your local and cloud projects — no terminal needed.
          </p>
        </div>
        <button className="btn" onClick={() => void onRefresh()}>
          <RefreshCw size={14} /> Refresh
        </button>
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

      {visible.length === 0 ? (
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
        <div style={{ display: "grid", gap: 8 }}>
          {visible.map((p) => {
            const isCloud = p.location_state === "cloud" || p.status === "archived";
            const vis = (p.visibility ?? "private").toUpperCase();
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
                    <span className="badge">{vis}</span>
                    <strong>{p.app_name || p.name}</strong>
                    {p.app_name && p.app_name !== p.name && (
                      <span className="muted" style={{ fontSize: 12 }}>({p.name})</span>
                    )}
                  </div>
                  <div className="muted" style={{ fontSize: 12, marginTop: 4 }}>
                    {p.description || p.local_path}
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
                      {busyId === p.id ? "Cloning..." : "Clone & Register"}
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
      )}
    </div>
  );
}
