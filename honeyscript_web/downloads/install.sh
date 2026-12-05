#!/usr/bin/env sh
# HoneyScript (HTML+) v2.2.0 — Linux x86_64 1-Line Installer
# Usage: curl -fsSL https://underlisted-x.com/honeyscript/downloads/install.sh | sh
set -eu

OS="$(uname -s)"
ARCH="$(uname -m)"
INSTALL_DIR="${HOME}/.honey/bin"
TARGET="${INSTALL_DIR}/honey"
BASE_URL="https://underlisted-x.com/honeyscript/downloads"

printf "\n  HoneyScript (HTML+) v2.2.0 Installer\n"
printf "  Don't break the internet or workflows. Extend it.\n\n"

case "$OS" in
  Linux)
    case "$ARCH" in
      x86_64|amd64) BIN_NAME="honey-linux-x64" ;;
      *)
        echo "Unsupported Linux architecture: $ARCH (x86_64 prebuilt available)." >&2
        exit 1
        ;;
    esac
    ;;
  *)
    echo "Prebuilt binary currently supports Linux x86_64 and Windows x64 (detected: $OS $ARCH)." >&2
    exit 1
    ;;
esac

mkdir -p "$INSTALL_DIR"
echo "-> Downloading ${BIN_NAME}..."
curl -fsSL "${BASE_URL}/${BIN_NAME}" -o "$TARGET"

if command -v sha256sum >/dev/null 2>&1; then
  EXPECTED="$(curl -fsSL "${BASE_URL}/SHA256SUMS.txt" | awk -v f="$BIN_NAME" '$2 == f { print $1 }')"
  if [ -n "$EXPECTED" ]; then
    ACTUAL="$(sha256sum "$TARGET" | awk '{ print $1 }')"
    if [ "$ACTUAL" != "$EXPECTED" ]; then
      rm -f "$TARGET"
      echo "SHA-256 checksum mismatch! Expected $EXPECTED, got $ACTUAL." >&2
      exit 1
    fi
    echo "-> Verified SHA-256 checksum."
  fi
fi

chmod +x "$TARGET"
"$TARGET" --version
echo "Installed to ${TARGET}"
case ":${PATH}:" in
  *":${INSTALL_DIR}:"*) ;;
  *) echo "Add to your shell profile: export PATH=\"${INSTALL_DIR}:\$PATH\"" ;;
esac
