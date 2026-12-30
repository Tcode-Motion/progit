import { useCallback, useEffect, useState } from "react";
import { GitBranch, GitCommit, History, RefreshCw, Plus, Trash2, Check, X } from "lucide-react";
import { api, BranchInfo, ChangedFile, CommitSummary, ProjectRecord, RepoStatus } from "../lib/api";
import { DiffViewer } from "../components/DiffViewer";

type RepoTab = "changes" | "history" | "branches" | "remotes" | "ignored";

export function RepositoryView({
  project,
  onNotify,
  onError,
}: {
  project: ProjectRecord | null;
  onNotify: (msg: string) => void;
  onError: (msg: string) => void;
}) {
  const [tab, setTab] = useState<RepoTab>("changes");
  const [status, setStatus] = useState<RepoStatus | null>(null);
  const [files, setFiles] = useState<ChangedFile[]>([]);
  const [selectedFile, setSelectedFile] = useState<ChangedFile | null>(null);
  const [diff, setDiff] = useState("");
  const [commitMsg, setCommitMsg] = useState("");
  const [history, setHistory] = useState<CommitSummary[]>([]);
  const [commitDetail, setCommitDetail] = useState("");
  const [branches, setBranches] = useState<BranchInfo[]>([]);
  const [newBranch, setNewBranch] = useState("");
  const [ignored, setIgnored] = useState<{ important: { path: string; reason: string }[]; regenerable: { path: string }[]; unknown: { path: string }[] } | null>(null);
  const [busy, setBusy] = useState(false);

  const refresh = useCallback(async () => {
    if (!project) return;
    setBusy(true);
    try {
      const [st, ch, hist, br] = await Promise.all([
        api.gitRepoStatus(project.local_path),
        api.gitChangedFiles(project.local_path),
        api.gitHistory(project.local_path, 40),
        api.gitBranches(project.local_path),
      ]);
      setStatus(st);
      setFiles(ch);
      setHistory(hist);
      setBranches(br);
    } catch (e) {
      onError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  }, [project, onError]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  if (!project) {
    return (
      <div className="empty-state">
        Select a registered project in <strong>Projects</strong> to inspect changes, diffs, commits, and branches.
      </div>
    );
  }

  const openDiff = async (f: ChangedFile) => {
    setSelectedFile(f);
    if (f.is_untracked) {
      setDiff("(Untracked file — stage to inspect diff or open folder to view.)");
      return;
    }
    try {
      const d = await api.gitFileDiff(project.local_path, f.path, f.is_staged && !f.is_unstaged);
      setDiff(d || "(No textual diff available — possibly binary file.)");
    } catch (e) {
      onError(e instanceof Error ? e.message : String(e));
    }
  };

  return (
    <div className="repo-view">
      <div className="page-header">
        <div>
          <h1>{project.name}</h1>
          <p className="mono">{project.local_path}</p>
        </div>
        <div className="row">
          {status && (
            <span className={`badge ${status.is_dirty ? "warn" : "ok"}`}>
              <GitBranch size={12} /> {status.branch ?? "(detached)"} • ↑{status.ahead} ↓{status.behind}
            </span>
          )}
          <button className="btn" disabled={busy} onClick={() => void refresh()}>
            <RefreshCw size={14} /> Refresh
          </button>
        </div>
      </div>

      <div className="subtabs">
        {(["changes", "history", "branches", "remotes", "ignored"] as RepoTab[]).map((t) => (
          <button key={t} className={`subtab ${tab === t ? "active" : ""}`} onClick={() => {
            setTab(t);
            if (t === "ignored" && !ignored) {
              void api.ignoredScan(project.local_path).then(setIgnored).catch((e) => onError(String(e)));
            }
          }}>
            {t.charAt(0).toUpperCase() + t.slice(1)}
            {t === "changes" && files.length > 0 ? ` (${files.length})` : ""}
          </button>
        ))}
      </div>

      {tab === "changes" && (
        <div className="split-pane">
          <div className="file-list-pane">
            <div className="pane-header">Changed Files</div>
            {files.length === 0 ? (
              <div className="empty-state small">Working tree clean.</div>
            ) : (
              files.map((f) => (
                <div key={f.path} className={`file-row ${selectedFile?.path === f.path ? "active" : ""}`} onClick={() => void openDiff(f)}>
                  <span className={`status-pill ${f.is_conflict ? "err" : f.is_staged ? "ok" : "warn"}`}>
                    {f.is_conflict ? "!" : f.is_untracked ? "?" : f.is_staged ? f.staged_status : f.unstaged_status}
                  </span>
                  <span className="file-path" title={f.path}>{f.path}</span>
                  <div className="file-actions" onClick={(e) => e.stopPropagation()}>
                    {f.is_staged ? (
                      <button className="icon-btn" title="Unstage" onClick={() => void api.gitUnstageFile(project.local_path, f.path).then(refresh).catch((e) => onError(String(e)))}>
                        <X size={13} />
                      </button>
                    ) : (
                      <button className="icon-btn" title="Stage" onClick={() => void api.gitStageFile(project.local_path, f.path).then(refresh).catch((e) => onError(String(e)))}>
                        <Check size={13} />
                      </button>
                    )}
                    {!f.is_untracked && (
                      <button className="icon-btn danger" title="Discard changes" onClick={() => {
                        if (window.confirm(`Discard ALL unstaged changes in "${f.path}"? This cannot be undone.`)) {
                          void api.gitDiscardFile(project.local_path, f.path).then(() => { onNotify(`Discarded ${f.path}`); return refresh(); }).catch((e) => onError(String(e)));
                        }
                      }}>
                        <Trash2 size={13} />
                      </button>
                    )}
                  </div>
                </div>
              ))
            )}
            <div className="commit-box">
              <textarea rows={3} placeholder="Commit message (commits staged changes)..." value={commitMsg} onChange={(e) => setCommitMsg(e.target.value)} />
              <button className="btn primary" disabled={busy || !commitMsg.trim() || !files.some((f) => f.is_staged)} onClick={() => {
                void api.gitCommit(project.local_path, commitMsg).then((oid) => {
                  setCommitMsg("");
                  onNotify(`Committed ${oid.slice(0, 7)}`);
                  return refresh();
                }).catch((e) => onError(String(e)));
              }}>
                <GitCommit size={14} /> Commit Staged Changes
              </button>
            </div>
          </div>
          <div className="diff-pane">
            <DiffViewer diff={diff} />
          </div>
        </div>
      )}

      {tab === "history" && (
        <div className="split-pane">
          <div className="file-list-pane">
            {history.length === 0 ? <div className="empty-state small">No commits yet.</div> : history.map((c) => (
              <div key={c.oid} className="file-row" onClick={() => void api.gitCommitDetail(project.local_path, c.oid).then(setCommitDetail).catch((e) => onError(String(e)))}>
                <History size={13} />
                <span className="file-path"><strong>{c.subject}</strong><br /><span className="muted">{c.short_oid} • {c.author}</span></span>
              </div>
            ))}
          </div>
          <div className="diff-pane">
            <DiffViewer diff={commitDetail} />
          </div>
        </div>
      )}

      {tab === "branches" && (
        <div className="card">
          <div className="row" style={{ marginBottom: 12 }}>
            <input placeholder="New branch name (e.g. feature/ui)" value={newBranch} onChange={(e) => setNewBranch(e.target.value)} />
            <button className="btn primary" disabled={!newBranch.trim()} onClick={() => void api.gitCreateBranch(project.local_path, newBranch, true).then(() => { setNewBranch(""); onNotify("Branch created & checked out"); return refresh(); }).catch((e) => onError(String(e)))}>
              <Plus size={14} /> Create & Switch
            </button>
          </div>
          <table className="table">
            <thead><tr><th>Branch</th><th>Tip</th><th>Upstream</th><th></th></tr></thead>
            <tbody>
              {branches.map((b) => (
                <tr key={b.name}>
                  <td><strong>{b.name}</strong> {b.is_current && <span className="badge ok">current</span>}</td>
                  <td className="mono">{b.tip_short_oid}</td>
                  <td className="muted">{b.upstream ?? "-"}</td>
                  <td className="row">
                    {!b.is_current && (
                      <>
                        <button className="btn" onClick={() => void api.gitSwitchBranch(project.local_path, b.name).then(() => { onNotify(`Switched to ${b.name}`); return refresh(); }).catch((e) => onError(String(e)))}>Switch</button>
                        <button className="btn danger" onClick={() => {
                          if (window.confirm(`Delete merged branch "${b.name}"?`)) {
                            void api.gitDeleteBranch(project.local_path, b.name).then(() => { onNotify(`Deleted ${b.name}`); return refresh(); }).catch((e) => onError(String(e)));
                          }
                        }}>Delete</button>
                      </>
                    )}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}

      {tab === "remotes" && (
        <div className="card">
          {!status || status.remotes.length === 0 ? <p className="muted">No Git remotes configured.</p> : (
            <table className="table">
              <thead><tr><th>Name</th><th>Fetch URL</th><th>Push URL</th></tr></thead>
              <tbody>
                {status.remotes.map((r) => (
                  <tr key={r.name}><td><strong>{r.name}</strong></td><td className="mono">{r.fetch_url}</td><td className="mono">{r.push_url}</td></tr>
                ))}
              </tbody>
            </table>
          )}
        </div>
      )}

      {tab === "ignored" && (
        <div className="card">
          {!ignored ? <p className="muted">Scanning ignored files…</p> : (
            <>
              <h3>Important ({ignored.important.length})</h3>
              {ignored.important.length === 0 ? <p className="muted">None detected.</p> : ignored.important.map((i) => <div key={i.path} className="mono">+ {i.path}</div>)}
              <h3 style={{ marginTop: 14 }}>Regenerable ({ignored.regenerable.length})</h3>
              {ignored.regenerable.length === 0 ? <p className="muted">None detected.</p> : ignored.regenerable.slice(0, 30).map((r) => <div key={r.path} className="muted mono">- {r.path}</div>)}
            </>
          )}
        </div>
      )}
    </div>
  );
}
