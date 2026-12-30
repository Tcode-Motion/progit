import { useState } from "react";

type Tab = "projects" | "vault" | "doctor" | "commands";

const COMMAND_REFERENCE = [
  { cmd: "pgh init", desc: "Create config.toml, SQLite DB (schema v2), and cache dir" },
  { cmd: "pgh doctor --json", desc: "Audit OS, Git, Git LFS, gh auth, config, and DB integrity" },
  { cmd: "pgh project add [path]", desc: "Register a local Git repository in ProGit" },
  { cmd: "pgh project list --json", desc: "List active and archived registered projects" },
  { cmd: "pgh sync --push", desc: "Push source commits and verify remote HEAD matches local" },
  { cmd: "pgh ignored scan", desc: "Classify ignored files into Important, Regenerable, or Unknown" },
  { cmd: "pgh vault init", desc: "Create .progit/ with XChaCha20-Poly1305 + Argon2id + 24-word BIP-39" },
  { cmd: "pgh backup", desc: "Encrypt important ignored files into .progit/objects/" },
  { cmd: "pgh vault verify", desc: "Verify AEAD tags, ciphertext hashes, and plaintext SHA-256" },
  { cmd: "pgh vault rotate-passphrase", desc: "Re-wrap Vault Root Key with a new passphrase and salt" },
  { cmd: "pgh restore <project> --recovery", desc: "Decrypt and restore files using only the 24-word recovery phrase" },
];

export default function App() {
  const [tab, setTab] = useState<Tab>("projects");

  return (
    <div className="layout">
      <aside className="sidebar">
        <div className="brand">
          ProGit Desktop
          <span>Powered by pgh CLI</span>
        </div>
        <button
          className={`nav-btn ${tab === "projects" ? "active" : ""}`}
          onClick={() => setTab("projects")}
        >
          Projects
        </button>
        <button
          className={`nav-btn ${tab === "vault" ? "active" : ""}`}
          onClick={() => setTab("vault")}
        >
          Encrypted Vault
        </button>
        <button
          className={`nav-btn ${tab === "doctor" ? "active" : ""}`}
          onClick={() => setTab("doctor")}
        >
          Diagnostics
        </button>
        <button
          className={`nav-btn ${tab === "commands" ? "active" : ""}`}
          onClick={() => setTab("commands")}
        >
          CLI Reference
        </button>
      </aside>

      <main className="main">
        {tab === "projects" && (
          <section>
            <h1>Projects</h1>
            <p className="muted">
              Register existing local Git repositories and monitor sync state before reclaiming disk space.
            </p>
            <div className="card">
              <span className="badge">Zero-Backend Local Registry</span>
              <p className="muted">
                This Tauri 2 frontend delegates directly to the local <code>pgh</code> CLI engine over JSON IPC — no cloud account or ProGit server required.
              </p>
              <pre className="code-block">pgh project list --json</pre>
            </div>
          </section>
        )}

        {tab === "vault" && (
          <section>
            <h1>Encrypted Vault (<code>.progit/</code>)</h1>
            <p className="muted">
              Client-side <strong>XChaCha20-Poly1305</strong> authenticated encryption with <strong>Argon2id</strong> key derivation and a 24-word <strong>BIP-39</strong> recovery phrase.
            </p>
            <div className="card">
              <p className="muted">
                Passphrases and recovery phrases are never logged or stored in Git. Run vault commands via the Tauri backend bridge or directly from your terminal:
              </p>
              <pre className="code-block">
                {"pgh ignored scan\npgh vault init\npgh backup\npgh vault verify"}
              </pre>
            </div>
          </section>
        )}

        {tab === "doctor" && (
          <section>
            <h1>Environment Diagnostics</h1>
            <p className="muted">
              Inspects OS, runtime, configuration, SQLite integrity, directory permissions, <code>git</code>, <code>git-lfs</code>, and <code>gh</code> authentication status without ever exposing tokens.
            </p>
            <div className="card">
              <pre className="code-block">pgh doctor --json</pre>
            </div>
          </section>
        )}

        {tab === "commands" && (
          <section>
            <h1>CLI Reference (<code>pgh</code>)</h1>
            <p className="muted">
              Naming distinction: <code>git</code> = Git CLI, <code>gh</code> = GitHub CLI, <code>pgh</code> = ProGit CLI.
            </p>
            {COMMAND_REFERENCE.map((item) => (
              <div className="card" key={item.cmd}>
                <code>{item.cmd}</code>
                <p className="muted" style={{ marginBottom: 0 }}>
                  {item.desc}
                </p>
              </div>
            ))}
          </section>
        )}
      </main>
    </div>
  );
}
