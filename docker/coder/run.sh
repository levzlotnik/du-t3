#!/usr/bin/env bash
set -euo pipefail

if [[ $# -lt 2 ]]; then
  cat >&2 <<'EOF'
Usage:
  docker/coder/run.sh <crate-dir> [--port <port|0>] [opencode run flags...] "<prompt>"

Examples:
  docker/coder/run.sh examples/registry \
    --model lan-tiger/deepseek-v4.1-flash-1017-q8-dspark \
    "Rebuild src/ and tests/..."

  # Headless with no live peek server:
  docker/coder/run.sh examples/registry --port 0 "Check crate..."
EOF
  exit 2
fi

CRATE_DIR="$(cd "$1" && pwd)"
shift

SERVE_PORT="${OPENCODE_SERVE_PORT:-4196}"
if [[ "${1:-}" == "--port" ]]; then
  SERVE_PORT="$2"
  shift 2
fi

IMAGE="${DU_T3_CODER_IMAGE:-du-t3-coder}"

CRATE_NAME="$(python3 -c '
import re, sys
text = open(sys.argv[1], encoding="utf-8").read()
m = re.search(r"^name\s*=\s*\"([^\"]+)\"", text, re.MULTILINE)
if not m:
    raise SystemExit("could not find package name in " + sys.argv[1])
print(m.group(1))
' "$CRATE_DIR/Cargo.toml")"

DOCKER_ARGS=(
  run --rm -i
  --network=host
  --user "$(id -u):$(id -g)"
  -e "DU_T3_CRATE_NAME=${CRATE_NAME}"
  -e "OPENCODE_SERVE_PORT=${SERVE_PORT}"
  -e "OPENCODE_PASSWORD=${OPENCODE_PASSWORD:-du-t3-coder}"
  -v "${CRATE_DIR}/src:/work/src"
)

if [[ -d "${CRATE_DIR}/tests" ]]; then
  DOCKER_ARGS+=(-v "${CRATE_DIR}/tests:/work/tests")
fi

if [[ -f "${HOME}/.config/opencode/opencode.json" ]]; then
  DOCKER_ARGS+=(-v "${HOME}/.config/opencode/opencode.json:/host-config/opencode.json:ro")
fi

if [[ -f "${HOME}/.local/share/opencode/auth.json" ]]; then
  DOCKER_ARGS+=(-v "${HOME}/.local/share/opencode/auth.json:/host-config/auth.json:ro")
fi

exec docker "${DOCKER_ARGS[@]}" "$IMAGE" "$@"
