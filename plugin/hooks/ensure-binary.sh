#!/bin/bash
set -euo pipefail

PLUGIN_ROOT="${CLAUDE_PLUGIN_ROOT}"
DATA_DIR="${CLAUDE_PLUGIN_DATA}"
REPO="<OWNER>/tmux-director"  # TODO: confirm release repo slug
INSTALLER_URL="https://raw.githubusercontent.com/navistau/claude-plugins/main/install-gh-release.sh"

VERSION=$(python3 -c "import json; print(json.load(open('${PLUGIN_ROOT}/.claude-plugin/plugin.json'))['version'])")

# Check local dev version file first (gitignored, manually created)
LOCAL_VERSION_FILE="${PLUGIN_ROOT}/data/.binary-version"
if [[ -f "$LOCAL_VERSION_FILE" ]] && [[ "$(cat "$LOCAL_VERSION_FILE")" == "$VERSION" ]]; then
  exit 0
fi

VERSION_FILE="${DATA_DIR}/.binary-version"
if [[ -f "${DATA_DIR}/bin/td" ]] && [[ -f "$VERSION_FILE" ]] && [[ "$(cat "$VERSION_FILE")" == "$VERSION" ]]; then
  exit 0
fi

echo "Installing tmux-director binary v${VERSION}..."
mkdir -p "${DATA_DIR}/bin"

curl -fsSL "$INSTALLER_URL" | bash -s -- \
  --repo "$REPO" \
  --binary "td" \
  --version "$VERSION" \
  --dest "${DATA_DIR}/bin"

echo "$VERSION" > "$VERSION_FILE"
