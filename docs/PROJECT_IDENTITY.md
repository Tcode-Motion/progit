# Project Identity

## Name & Category

- **Product Name:** ProGit
- **Category:** GitHub-powered Project Storage, Backup & Workspace Manager
- **Primary Interface:** Command-Line Interface (`progit`)
- **Future Interface:** Basic desktop GUI (Tauri 2 + React + TypeScript), expandable over time

## Mission

Enable developers to manage hundreds of large software projects on machines with limited disk space—safely offloading inactive projects to GitHub with zero loss of source code or important Git-ignored files, and without giving up ownership or privacy.

## Core Principles

1. **User Ownership First:** Users own their GitHub repositories, their recovery credentials, and their encrypted backups. No ProGit account, subscription, or ProGit-operated server is ever required.
2. **Zero-Trust Remote Storage:** Everything sensitive is encrypted client-side before upload. Repository visibility or `.progit/` being hidden is never treated as a security boundary.
3. **CLI-First, Automation-Friendly:** Every workflow is designed around a clean, scriptable CLI with predictable exit codes, structured output options, and safe interactive confirmations for destructive actions.
4. **Real Git Fidelity:** ProGit builds on the real `git` CLI instead of reinventing Git. Users' repositories remain standard, interoperable Git repositories.
5. **Verify Before You Delete:** Local disk space is only reclaimed after Git synchronization and encrypted backup integrity are explicitly verified.
6. **Cross-Platform Parity:** Windows, macOS, and Linux are first-class targets from day one.
7. **Practical & Maintainable:** Modular Rust workspace with clear boundaries, minimal bloat, and explicit records of trade-offs and open decisions.

## Non-Goals

- Replacing Git or GitHub.
- Acting as a general-purpose cloud drive for arbitrary non-project files.
- Running a ProGit-hosted SaaS backend, account system, or key escrow service.
- Backing up reproducible build caches or package stores (`node_modules`, `target/`, etc.) that can be cleanly regenerated.
