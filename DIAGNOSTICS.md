# Diagnostics map — DTT failure modes × rustc codes

The correspondence between **high-level type-theoretic obligation failure modes** (our
taxonomy — what the driver diagnoses) and the rustc errors that enforce them, per rustc
version. Rows = failure modes (the stable vocabulary); columns = rustc versions (codes and
renderings drift across versions; **acceptance stays rustc's in every column** — the
obligations are real trait bounds, so nothing unsound compiles regardless).

**Maintenance protocol:** every toolchain migration re-verifies the columns (the T11-style
re-bless + re-audit); every new corpus fixture adds/updates a row with its capture. The
driver's classifier does **not** key off this table at runtime — it infers modes from the
obligation graph (`full_project.md` §`dtt-driver`, pipeline steps 1–5) — this doc is the
human tracker, the Driver-B acceptance spec, and the briefing doc for agents translating
Lean4 theorems into the eDSL (mode → what rustc will say → what fix discharges it).

| DTT failure mode | enforced in (rustc pass) | 1.91.1 — probe era | 1.99.1 — current pin, default solver mix | 1.99.1 — forced new solver |
|---|---|---|---|---|
| non-exhaustive match (missing arm) | WF check (`check_type_wf`) | E0046 ``missing: `Cons` `` | E0046 (same) | E0046 (same) |
| rogue membership of a sealed domain (closure) | coherence / trait selection | E0277 + sealed-trait note | E0277 + spanned impl help | E0277 |
| seal naming (`{Domain}::sealed::Seal` from downstream) | **resolution** (pre-driver-window — see §`dtt-driver`) | E0603 | E0603 (same) | E0603 (same) |
| level monomorphism violation (Π instantiated at the wrong level) | typeck (projection unification) | E0271 | E0271 | **E0277** ← live-observed drift (2026-10-26 demo) — the reason the driver runs the default mix |
| determinism (conflicting impls at a family point) | coherence | E0119 | E0119 | E0119 (next-solver coherence emits it — T11-verified) |
| law-18 spelling (trait where-clause where an ATB bound is required) | typeck, at the GAT value | E0277 | E0277 | unmeasured |
| wrong tooth value (non-vacuity control) | typeck | E0277 ×2 | E0277 ×2 (help-text drift: rustc dropped its `#48214` issue pointer) | unmeasured |
| GAT bound as bare `Self` (law 7) | WF | E0277 ×2 | unmeasured (p10-validated on 1.91.1) | unmeasured |
| Girard cap (`Succ<L2>` / `L2: LSucc`) | typeck | E0277 unmet obligation | unmeasured (p12/p14-validated on 1.91.1) | unmeasured |

Cell provenance: corpus fixtures `crates/dtt-corpus/tests/ui/` (`missing_arm`,
`missing_motive_arm`, `rogue_impl`, `seal_path`, `pi_monomorphism`, `rogue_tmd`,
`spelling1`, `concat_wrongtooth`), probe artifacts under `tmp/probe-*/` (p10 law 7, p12/p14
cap), and the 2026-10-26 driver demo (scratch, captured in chat) for the forced-new column.
**unmeasured** = no capture yet — Driver-B's fixture suite fills those cells.