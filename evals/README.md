# `du-t3` Agent Evals

Orthogonal end-to-end LLM coding evaluations exercising `du-t3`'s `program!`
surface syntax, `du-t3-driver` diagnostics, typed-hole refinement (`?name`),
and the 13-tool `cargo-du-t3 mcp` server inside the isolated `docker/coder`
harness.

Each eval directory is a standalone Cargo crate (`[workspace]`) intentionally
containing unfinished named typed holes (`?name`) and a complete integration
test suite that must pass once every hole is filled.

## Tier-1 Orthogonal Hole-Filling Suite (B1–B4)

| ID | Directory | Feature Slice | Holes |
|---|---|---|---:|
| **B1** | `evals/b1_numerics` | Fixed-width doubling tower (`TNibble`, `TUint8`..`TUint1024::Mul -> TUint2048`, `_Let_d` diamond DAGs, Karatsuba, `Reify`/`ReifyHex`) | 15 |
| **B2** | `evals/b2_gadt` | ATB-indexed `TVec`/`TFin`, `=> !` impossible arms, `PiMotive`, depth-2 `below`/`BRecOn`, `where IsDefEq` | 10 |
| **B3** | `evals/b3_pi` | `decl zfn`, direct `impl zfn ... for Target<...>;`, higher-order combinators, large elimination `Fam<N>: Type` | 10 |
| **B4** | `evals/b4_runtime` | Stateful `zenum`, `zstruct` with `'a`/`const`/`fn`, `AsDynTrait`, domain-attached `macro_rules!`, `compile_fail` doctest | 8 |

## Running an Eval

Always copy a seed to a scratch directory before running `docker/coder/run.sh`,
since the container mounts `<crate-dir>/src` and `<crate-dir>/tests` read-write
into `/work` (leaving the seed in `evals/` untouched).

### 1. Build (or Load) the Coder Image

From the repository root:

```bash
docker build -f docker/coder/Dockerfile -t du-t3-coder:latest .
```

Or ship an already-built image to another machine on your LAN:

```bash
docker save du-t3-coder:latest | gzip | ssh <user>@<lan-host> 'gunzip | docker load'
```

### 2. Run One or More Evals

Ensure `~/.config/opencode/opencode.json` (and `~/.local/share/opencode/auth.json`
if needed) has your target provider/model configured. If the LLM server runs on
`localhost` of the Docker host, add `--host-network` (or `--add-host-gateway`).

```bash
PROMPT="Fill every named typed hole (?name) in this crate using the du-t3 MCP tools (list_holes, inspect_hole, fill_holes, check, list_program, list_domain, suggest_arms, show_definition, eval, check_eq, cargo_verify). Keep all code in clean userspace Value color (no HasEval/NormalForm/Expr/Canonical/__NF), respect every test and doc comment, and verify the crate passes cargo_verify in check, test, and doc modes with zero remaining holes."

MODEL="lan-leopard/qwen4-35b-a3b-fp8"
STAMP="$(date -u +%Y%m%d-%H%M%S)"

for name in b1_numerics b2_gadt b3_pi b4_runtime; do
  rm -rf "/tmp/dx-trial-${name}"
  cp -r "evals/${name}" "/tmp/dx-trial-${name}"
done

# Run headless (can be launched in parallel with distinct --log-dir paths):
DU_T3_CODER_IMAGE=du-t3-coder:latest \
  docker/coder/run.sh /tmp/dx-trial-b1_numerics \
    --port 0 \
    --workflow fill_holes \
    --timeout 1800 \
    --log-dir "semantics_probes/dx_loop_logs/b1_numerics-${STAMP}" \
    --model "${MODEL}" \
    "${PROMPT}"
```

### 3. Inspect Results

Each log directory records `summary.json`, `gates.json`, `meta.json`,
`changes.diff`, `transcript.txt`, `opencode.db`, and `session-*.json`:

```bash
python3 docker/coder/inspect_trajectory.py <log-dir> --tools-only
```
