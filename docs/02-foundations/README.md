# 02 — Minimal Kernel Philosophy

The core architectural bet of **`du-t3`** is simple: **do not write a type checker — make `rustc`'s own trait solver the sole soundness kernel.**

---

## Why `rustc` as the Kernel?

Traditional dependent-type systems embedded in host languages either run an external checker (splitting the build and trusting two different type worlds) or encode everything with fragile ad-hoc traits that leak implementation details across crates.

In `du-t3`:
- **`crates/du-t3-core`** is a tiny, zero-dependency, hand-written kernel defining only **6 judgement traits**, **`Unit`**, **`Void`** (`Void::Absurd`), and the self-hosted **`Dtt::ExprKind`** meta-domain. It is never macro-emitted.
- **`crates/du-t3-macros`** is an untrusted syntax translator: even if the proc-macro emitted malformed code, `rustc` itself rejects every ill-typed term, non-exhaustive match, duplicate arm, rogue constructor, or broken equality witness.
- **`crates/du-t3-driver`** (`cargo-du-t3`) is a proactive reflection, termination, typed-hole, and UX pass that sits *above* the kernel: it gives crisp `[dtt]` errors and IDE/MCP interactivity without ever weakening `rustc`'s soundness guarantees.

---

## What `du-t3` Checks in Plain Stable `rustc` vs. `cargo-du-t3`

| Guarantee | Plain Stable `rustc` (`du-t3-core` + `du-t3-macros`) | Added by `cargo-du-t3` (`du-t3-driver`) |
|---|---|---|
| Type checking & conversion (`TypeCheck` / `IsDefEq`) | **Enforced** (`E0277`, `E0271`) | Preempted with pretty `[dtt]` diffs + `eval` / `check-eq` |
| Match exhaustiveness & determinism | **Enforced** (`E0046`, `E0119`) | Paste-ready arm synthesis (`suggest-arms`, LSP quick-fixes) |
| Constructor & `zstruct` closure / sealing | **Enforced** (`E0277`, `E0603` on private `seal::Sealed`) | Closed-world audit across rogue `InferType` / `Gate` impls |
| GADT index refinement (ATB bounds) | **Enforced** (`E0271`) | Explicit `missing_atb` check before solver overflow |
| Named typed holes (`?name`) | **Rejected** (`E0277` — uninhabited `Hole` cannot evaluate) | Full backwards obligation inference, suggestions, `fill-hole` |
| Totality / termination | Solver recursion limit (`E0275`) at call sites | Proactive **Size-Change Termination (SCT)** at definition time |

---

## Pages in This Section

1. **[`judgements.md`](judgements.md)** — the 6 kernel traits (`Expr`, `Eval`, `IsDefEq`, `Type`, `InferType`, `TypeCheck`) and the `AsTrait` supertrait axiom.
2. **[`evaluation.md`](evaluation.md)** — how `rustc` evaluates `Eval`, `HasElim::Elim`, `CanCall`/`Call`, `ReturnCheck`, and `ArmCheck`.
3. **[`domain-abi.md`](domain-abi.md)** — the uniform `{formation, intro, elim, conv}` ABI, sealing, `Unit`, `Void::Absurd`, and non-vacuity.
4. **[`reflection.md`](reflection.md)** — self-hosted `Dtt::ExprKind` (17 relational constructors + sealed `IsDomainKind` & `IsHoleEnclosingKind`).
5. **[`solver-mechanics.md`](solver-mechanics.md)** — `ParamEnv` normalization, avoiding `E0284`/`E0271` shadowing, and compatibility across both the default solver and `-Znext-solver`.
