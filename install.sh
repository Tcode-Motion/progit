#!/usr/bin/env sh
# One-line installer for ProGit CLI (pgh) on macOS & Linux.
# Usage: curl -fsSL https://raw.githubusercontent.com/Tcode-Motion/progit/main/install.sh | sh
set -eu

REPO="Tcode-Motion/progit"
OS="$(uname -s)"
ARCH="$(uname -m)"

case "${OS}-${ARCH}" in
  Linux-x86_64)  TARGET="x86_64-unknown-linux-gnu" ;;
  Darwin-arm64)  TARGET="aarch64-apple-darwin" ;;
  *)
    echo "Prebuilt binary not configured for ${OS}-${ARCH}. Trying Cargo install..."
    exec cargo install --git "https://github.com/${REPO}.git" progit-cli --force
    ;;
esac

ASSET="pgh-${TARGET}"
INSTALL_DIR="${HOME}/.local/bin"
URL="https://github.com/${REPO}/releases/latest/download/${ASSET}"
SUM_URL="${URL}.sha256"

echo "Installing ProGit (pgh) for ${TARGET}..."
mkdir -p "${INSTALL_DIR}"
TMP="$(mktemp)"
trap 'rm -f "${TMP}" "${TMP}.sha256"' EXIT

if ! curl -fsSL "${URL}" -o "${TMP}"; then
  echo "No prebuilt release asset found yet. Falling back to Cargo..."
  exec cargo install --git "https://github.com/${REPO}.git" progit-cli --force
fi

if curl -fsSL "${SUM_URL}" -o "${TMP}.sha256"; then
  EXPECTED="$(awk '{print $1}' "${TMP}.sha256")"
  if command -v sha256sum >/dev/null 2>&1; then
    ACTUAL="$(sha256sum "${TMP}" | awk '{print $1}')"
  else
    ACTUAL="$(shasum -a 256 "${TMP}" | awk '{print $1}')"
  fi
  if [ "${EXPECTED}" != "${ACTUAL}" ]; then
    echo "ERROR: SHA-256 verification failed!" >&2
    exit 1
  fi
  echo "[OK] SHA-256 verified"
fi

chmod +x "${TMP}"
mv "${TMP}" "${INSTALL_DIR}/pgh"
echo "Installed pgh to ${INSTALL_DIR}/pgh"
echo "Ensure ${INSTALL_DIR} is in your PATH, then run: pgh guide"
