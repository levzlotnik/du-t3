# Containerized OpenCode Coder (`docker/coder`)

`docker/coder/` packages a container-isolated OpenCode coding agent preloaded with the pinned Rust `1.99.1` toolchain (`rustc-dev`, `rust-src`, `rust-analyzer`, `clippy`, `rustfmt`), `cargo-du-t3` (CLI wrapper + 13-tool MCP server), the 4 public userspace `du-t3` crates at `/opt/du-t3`, the full public userspace documentation book at `/opt/du-t3-docs/`, and the canonical `du-t3` skill.

---

## 1. Building the Image

Build from the repository root (`.dockerignore` automatically excludes `/target`, `/.git`, and `/semantics_probes`):

```bash
docker build -f docker/coder/Dockerfile -t du-t3-coder .
```

The build runs three stages:
1. **`base`**: Debian bookworm-slim + `build-essential`, `ca-certificates`, `curl`, `diffutils`, `jq`, and rustup `1.99.1` with all components pinned in `rust-toolchain.toml`.
2. **`builder`**: Compiles `cargo-du-t3 --release --features driver` using BuildKit cache mounts.
3. **`runtime`**: Installs `opencode`, copies `cargo-du-t3`, the 4 public userspace crates (`/opt/du-t3`), the public docs (`/opt/du-t3-docs/`), static workspace templates (`/opt/du-t3-template/`), and pre-warms `/opt/cargo-home-seed` + `/opt/cargo-target-seed` while smoke-testing `cargo du-t3 check`, `cargo du-t3 list-program --json`, and the `cargo-du-t3 mcp` stdio `initialize` handshake.

---

## 2. Running the Agent

```bash
# Default run with live browser peek on http://127.0.0.1:4196
docker/coder/run.sh examples/registry \
  --model <provider>/<model> \
  "Add a typed aggregate query and tests"

# Read-only audit (mounts src/ and tests/ :ro, headless by default)
docker/coder/run.sh examples/tensor --workflow audit \
  --model <provider>/<model> \
  "Audit unsafe boundaries and DTT invariants"

# Headless run with custom trajectory directory and 20-minute timeout
docker/coder/run.sh examples/bytecode \
  --port 0 \
  --timeout 1200 \
  --log-dir semantics_probes/coder_logs/bytecode-run \
  --model <provider>/<model> \
  "Fill all remaining ?name typed holes"
```

### Live Browser & TUI Peek

By default, `run.sh` uses Docker's **bridge network** (keeping host `127.0.0.1` services isolated while preserving outbound access to `crates.io`, `webfetch`, search providers, and LAN LLM servers) and publishes only the OpenCode server port on host loopback (`-p 127.0.0.1:<port>:<port>`), with `opencode serve --hostname 0.0.0.0` inside the container and a fresh randomized `OPENCODE_PASSWORD` printed to stderr.

- Pass `--port 0` to run headless (`opencode run --standalone --auto`).
- Pass `--add-host-gateway` if your provider runs on host `localhost` (`host.docker.internal`).
- Pass `--host-network` only if you explicitly need `--network=host`.

---

## 3. Isolation & Security Model

Every run applies:
- Non-root execution matching host UID/GID (`--user "$(id -u):$(id -g)"`)
- `--init`, `--cap-drop=ALL`, `--security-opt=no-new-privileges`
- Resource limits (`--memory 8g`, `--cpus 4`, `--pids-limit 512`, `--stop-timeout 20`, configurable via flags)
- Only `src/` (and `tests/` if present) bind-mounted into `/work`; `.git/` and the Docker socket are never mounted
- Read-only mounts (`:ro`) for `--read-only` and `--workflow explore|audit`
- Writable per-container `/tmp/cargo-home` and `/tmp/cargo-target` seeded from `/opt/cargo-*-seed` (fast warm builds for `du-t3`, plus full `crates.io` support when adding external crates)
- Explicit `opencode.json` allow rules for `/opt/du-t3-docs/*` and OpenCode's `/tmp/coder-home/.local/share/opencode/tool-output/*` spillover directory, plus deny rules protecting `/opt/du-t3/*`, `/tmp/coder-home/.config/*`, `/tmp/coder-home/.local/share/opencode/auth.json`, and `/host-config/*`

---

## 4. Workflow Agents (`docker/coder/assets/agents/*.md`)

Each workflow is its own OpenCode agent Markdown file with dedicated instructions and frontmatter permissions (`--workflow <name>` automatically passes `--agent <name>`):

| Agent / `--workflow` | Mount Mode | Permissions & Focus |
|---|---|---|
| `build` *(default)* | read-write | General userspace `du-t3` development |
| `new_project` | read-write | Two-phase crate bootstrap (scaffold with `?name` holes → refine → test) |
| `new_feature` | read-write | Two-phase feature implementation in an existing crate |
| `fill_holes` | read-write | Batch typed-hole refinement loop (`list_holes` / `inspect_hole` / `fill_holes`) without weakening signatures |
| `fix` | read-write | Minimal surgical compiler/driver/test repair |
| `explore` | **`:ro`**, headless default | Read-only exploration (`edit`/`write` denied; only read-only `cargo` commands allowed) |
| `audit` | **`:ro`**, headless default | Read-only adversarial audit (`edit`/`write` denied; only read-only `cargo` commands allowed) |

---

## 5. Trajectories, Reasoning Inspection, & Verification Gates

Unless `--log-dir none` is passed, `run.sh` records a complete lossless artifact bundle under `semantics_probes/coder_logs/<crate>-<timestamp>/`:

- `meta.json` — crate name/dir, image digest, host `git HEAD`, workflow, start timestamp, and OpenCode args
- `transcript.txt` — live OpenCode stdout/stderr
- `session-*.json` — exported OpenCode sessions including **full verbatim model reasoning (`type: "reasoning"`)**, every tool call's inputs & outputs, and per-turn + total token counts (`input`, `output`, `reasoning`, `cache`) — exported cleanly on `EXIT`, `SIGTERM`, and `SIGINT`
- `opencode.db*` & `opencode-serve.log` — raw OpenCode SQLite database and server log
- `changes.diff` — unified before/after diff of `/work/src` and `/work/tests`
- `gates.json` — post-run verification gate results (`cargo du-t3 check --json`, `cargo test`, `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps`, and `<1000` LoC check; skipped for read-only runs or `--no-gates`)
- `summary.json` — completion timestamp, agent exit code, gate status, and exported trajectory count

Inspect any run directory or `session-*.json` on the host (with full reasoning, tool payloads, gates, and diff) via the scripts in `evals/scripts/` (see [`evals/README.md`](https://github.com/levzlotnik/du-t3/blob/main/evals/README.md)):

```bash
# Full trajectory + reasoning + tool calls + gates + diff
evals/scripts/inspect_trajectory.py semantics_probes/coder_logs/<run-dir>

# Reasoning traces only (or --tools-only / --turn N / --max-tool-output 500)
evals/scripts/inspect_trajectory.py semantics_probes/coder_logs/<run-dir> --reasoning-only

# Aggregate token, throughput, and MCP latency metrics across trials
evals/scripts/extract_trajectories.py semantics_probes/coder_logs/<run-dir>
```
