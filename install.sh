#!/bin/bash
set -euo pipefail

# Knute installer
# Usage: curl -fsSL https://raw.githubusercontent.com/askasp/knute/main/install.sh | bash

REPO="askasp/knute"
INSTALL_DIR="${KNUTE_INSTALL_DIR:-/usr/local/bin}"
BINARY_NAME="knute"

# Detect OS and architecture
detect_platform() {
  local os arch

  os="$(uname -s)"
  arch="$(uname -m)"

  case "$os" in
    Linux)  os="linux" ;;
    Darwin) os="macos" ;;
    *)
      echo "Error: Unsupported OS: $os"
      exit 1
      ;;
  esac

  case "$arch" in
    x86_64|amd64)  arch="amd64" ;;
    arm64|aarch64) arch="arm64" ;;
    *)
      echo "Error: Unsupported architecture: $arch"
      exit 1
      ;;
  esac

  echo "${os}_${arch}"
}

# Get the latest release tag from GitHub
get_latest_version() {
  curl -fsSL "https://api.github.com/repos/${REPO}/releases/latest" \
    | grep '"tag_name"' \
    | head -1 \
    | sed -E 's/.*"tag_name": *"([^"]+)".*/\1/'
}

main() {
  local platform version download_url tmp_dir

  platform="$(detect_platform)"
  echo "Detected platform: ${platform}"

  # Check for supported platform
  case "$platform" in
    linux_amd64|macos_arm64) ;;
    *)
      echo "Error: No prebuilt binary for ${platform}"
      echo "Supported: linux_amd64, macos_arm64"
      exit 1
      ;;
  esac

  echo "Fetching latest version..."
  version="$(get_latest_version)"

  if [ -z "$version" ]; then
    echo "Error: Could not determine latest version"
    exit 1
  fi

  echo "Installing knute ${version}..."

  download_url="https://github.com/${REPO}/releases/download/${version}/knute_${platform}"

  tmp_dir="$(mktemp -d)"
  trap 'rm -rf "$tmp_dir"' EXIT

  echo "Downloading ${download_url}..."
  curl -fSL "$download_url" -o "${tmp_dir}/${BINARY_NAME}"
  chmod +x "${tmp_dir}/${BINARY_NAME}"

  # Install - try with sudo if needed
  if [ -w "$INSTALL_DIR" ]; then
    mv "${tmp_dir}/${BINARY_NAME}" "${INSTALL_DIR}/${BINARY_NAME}"
  else
    echo "Installing to ${INSTALL_DIR} (requires sudo)..."
    sudo mv "${tmp_dir}/${BINARY_NAME}" "${INSTALL_DIR}/${BINARY_NAME}"
  fi

  echo ""
  echo "knute ${version} installed to ${INSTALL_DIR}/${BINARY_NAME}"
  echo ""
  echo "Run 'knute' in a git repo to start."
}

main
