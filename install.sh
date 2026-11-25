#!/bin/sh
# Fray POSIX Shell Installer
# Usage: curl -fsSL https://raw.githubusercontent.com/Realdhiru/fray/main/install.sh | sh
set -e

REPO="Realdhiru/fray"
BIN_NAME="fray"
INSTALL_DIR="${BIN_DIR:-$HOME/.local/bin}"

# 1. Detect Operating System
OS="$(uname -s)"
case "$OS" in
    Linux*)     PLATFORM="unknown-linux-gnu" ;;
    Darwin*)    PLATFORM="apple-darwin" ;;
    *)
        echo "Error: Unsupported operating system: $OS" >&2
        echo "For Windows, use: iwr -useb https://raw.githubusercontent.com/$REPO/main/install.ps1 | iex" >&2
        exit 1
        ;;
esac

# 2. Detect Hardware Architecture
ARCH="$(uname -m)"
case "$ARCH" in
    x86_64*|amd64*) ARCH_TARGET="x86_64" ;;
    aarch64*|arm64*) ARCH_TARGET="aarch64" ;;
    *)
        echo "Error: Unsupported architecture: $ARCH" >&2
        exit 1
        ;;
esac

TARGET="${ARCH_TARGET}-${PLATFORM}"
TAG="${FRAY_VERSION:-latest}"

if [ "$TAG" = "latest" ]; then
    RELEASE_URL="https://github.com/${REPO}/releases/latest/download"
else
    RELEASE_URL="https://github.com/${REPO}/releases/download/${TAG}"
fi

ARCHIVE_NAME="fray-${TARGET}.tar.gz"
DOWNLOAD_URL="${RELEASE_URL}/${ARCHIVE_NAME}"
CHECKSUMS_URL="${RELEASE_URL}/checksums.sha256"

TMP_DIR="$(mktemp -d -t fray-install-XXXXXX)"
cleanup() {
    rm -rf "$TMP_DIR"
}
trap cleanup EXIT INT TERM

echo "==> Installing fray AI music stem separator (${TARGET})..."

# 3. Download Release Archive & Checksums
if command -v curl >/dev/null 2>&1; then
    curl -fsSL "$DOWNLOAD_URL" -o "$TMP_DIR/$ARCHIVE_NAME" || {
        echo "Error: Failed to download release archive from $DOWNLOAD_URL" >&2
        exit 1
    }
    curl -fsSL "$CHECKSUMS_URL" -o "$TMP_DIR/checksums.sha256" || true
elif command -v wget >/dev/null 2>&1; then
    wget -q "$DOWNLOAD_URL" -O "$TMP_DIR/$ARCHIVE_NAME" || {
        echo "Error: Failed to download release archive from $DOWNLOAD_URL" >&2
        exit 1
    }
    wget -q "$CHECKSUMS_URL" -O "$TMP_DIR/checksums.sha256" || true
else
    echo "Error: curl or wget is required for installation." >&2
    exit 1
fi

# 4. Verify SHA-256 Checksum if checksums file available
if [ -f "$TMP_DIR/checksums.sha256" ]; then
    echo "==> Verifying SHA-256 checksum..."
    EXPECTED_HASH="$(grep "$ARCHIVE_NAME" "$TMP_DIR/checksums.sha256" 2>/dev/null | awk '{print $1}' || true)"
    if [ -n "$EXPECTED_HASH" ]; then
        if command -v sha256sum >/dev/null 2>&1; then
            ACTUAL_HASH="$(sha256sum "$TMP_DIR/$ARCHIVE_NAME" | awk '{print $1}')"
        elif command -v shasum >/dev/null 2>&1; then
            ACTUAL_HASH="$(shasum -a 256 "$TMP_DIR/$ARCHIVE_NAME" | awk '{print $1}')"
        else
            ACTUAL_HASH=""
        fi

        if [ -n "$ACTUAL_HASH" ]; then
            if [ "$EXPECTED_HASH" != "$ACTUAL_HASH" ]; then
                echo "Error: Checksum mismatch!" >&2
                echo "  Expected: $EXPECTED_HASH" >&2
                echo "  Actual:   $ACTUAL_HASH" >&2
                exit 1
            fi
            echo "    Checksum OK: $ACTUAL_HASH"
        fi
    fi
fi

# 5. Extract and Install
tar -xzf "$TMP_DIR/$ARCHIVE_NAME" -C "$TMP_DIR"
mkdir -p "$INSTALL_DIR"
install -m 755 "$TMP_DIR/fray" "$INSTALL_DIR/$BIN_NAME"

echo "==> Successfully installed fray to $INSTALL_DIR/$BIN_NAME"

# 6. PATH verification
case ":$PATH:" in
    *:"$INSTALL_DIR":*) ;;
    *)
        echo ""
        echo "Notice: $INSTALL_DIR is not currently in your \$PATH."
        echo "Add it by running or placing in your shell profile (~/.bashrc or ~/.zshrc):"
        echo "    export PATH=\"$INSTALL_DIR:\$PATH\""
        echo ""
        ;;
esac

echo "Run 'fray' to launch the interactive terminal interface."
