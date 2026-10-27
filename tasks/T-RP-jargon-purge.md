# T-RP — the jargon purge (housekeeping)

**User-ordered 2026-10-27.** **Depends on:** nothing. **Writes:** every file under
**Scope** below that contained the banned term; `tasks/README.md` (one status row);
**NOT** git history (past commit messages stay as they are).

## Why

The project's docs and crate comments carried a private four-letter verb (and its
inflections — ~246 tracked occurrences + 26 in `tmp/probe-17/`) that the author of
this project cannot read: it was never defined anywhere, and it spread from agent
chat prose into the repo. This task purges it and replaces it with plain language.
**It is deliberately not spelled in this doc** — this doc is tracked, and the purge's
acceptance is a tracked-file grep for it. **Every old spelling remains recoverable
from the purge commit's diff in git history** — that diff is the complete
before/after record, so this doc never needs to quote the old forms.

## The glossary — the four senses, and what to write instead

| # | sense | write instead |
|---|---|---|
| 1 | a bound appears in a site's where-clause / bound list (site = impl, trait, blanket, ATB declaration) | the bound is **assumed at** the site / the site **carries the bound** |
| 2 | a parameter is carried at a position (`L2` carried by `Ind`; `L` carried by the `Domain` record; level params carried as ATBs on `AsType`) | **carried by** / **carried as an ATB on** |
| 3 | depends on / rests on (soundness **rests on** the seals; the guard holds **by emission**) | **rests on** / **depends on** |
| 4 | builds against (**builds against** `rustc_private`) | **builds against** |

Derived vocabulary (old compounds → new; old spellings in the purge commit's diff):

- the ledger compound → **bounds ledger**.
- the zero-form compounds → **no extra bounds** / **bound-free** / **no where-clauses**.
- the heavy compound → **assumption-heavy**.
- the cap / `Succ` / `Max` compounds → **the cap bound** / **the `LSucc` bound** /
  **the `LMax` bound**.
- the two-form compounds → **two-bound form** / **mixed two-bound**.
- the assumption compound → **assumption bound**.
- the all-caps label of a frozen probe-10 note, quoted from FINDINGS → **p10's
  blanket-form question** — reference the frozen artifact by location, never by its
  label (the label itself contained the banned string).

## Scope

**In scope (edit):**

1. Every **tracked** file containing the term — all of them, any extension:
   `*.md` (root docs, `tasks/`), `crates/**/*.rs` (doc comments, inline comments,
   assert-message strings), `crates/*/Cargo.toml` (comments).
   Find with: `git ls-files | xargs grep -liE '\b(rid[e]|rid[e]s|rid[e]ing)\b'`
   (the bracket breaks the pattern's own match; the real pattern spells the verb).
2. `tmp/probe-17/**` — the current 1.99.1 golden (this session's artifact;
   T9 inherits whatever it says):
   - `.rs` comment edits must **preserve line counts** (the err-*.txt captures quote
     `file:line:col` spans — reword in place, never add/remove lines).
   - `err-*.txt` verbatim rustc dumps: **do not touch** (verified: none contains
     the term except the one below).
   - `err-t-ambient-leak.txt` is hand-written prose (not a rustc dump): edit it —
     keep its line count stable too if you can; if a one-line edit cannot fit,
     rewrite that note file fully (it is prose, no spans point into it).

**Out of scope (do NOT edit):**

- `tmp/probe-01..16/**` and `tmp/driver-explore/**` — frozen 1.91.1 validation
  history; AGENTS.md forbids re-blessing/fixing them. They keep their old spellings
  forever.
- Git history (past commit messages).

## Rules

- **Dedicated write/edit tools only** — never author or modify files through bash
  (no heredocs, `cat >`, `echo >`, `tee`, `sed -i`, `>` redirection). Bash is for
  running the toolchain and greps only.
- Keep **law numbers and section anchors stable** (FINDINGS' "law 3", "law 19",
  §7e, §8a, etc.) — other docs cross-reference them by number. Re-word law
  *texts*, never renumber.
- Keep every technical statement's meaning intact — a vocabulary swap, not a
  redesign. If a sentence's meaning is unclear, flag it in the report rather than
  guessing.
- Comments in `crates/dtt-corpus/tests/ui/*.rs` fixtures: safe to edit (verified —
  no blessed `.stderr` quotes a banned-term line).
- `golden.rs` assert-**message strings** containing the term get reworded; the
  **asserted token strings** (the pinned where-clause strings) must not change —
  only the prose around them.

## Acceptance

1. The whole-word case-insensitive grep for the verb (three inflections,
   `\b`-delimited) over tracked files (`git ls-files`) → **zero matches**.
2. Same grep over `tmp/probe-17/` → **zero matches**.
3. `cargo build` at the workspace root: green.
4. `cargo test` at the workspace root: **all suites green, same counts as before**
   (10 `test result: ok` lines).
5. The trybuild suite untouched (`git status` shows no `.stderr` changes).
6. Line counts of `tmp/probe-17/*.rs` unchanged (`wc -l` before == after).
7. Re-run the probe verdicts — all 11 exit codes unchanged
   (`cd tmp/probe-17 && rustc --edition 2024 <f>.rs -o /tmp/opencode/rp/<f>`):
   pos/exists/t-ambient-leak exit 0; the other 8 fail with the same error codes.

## Report

Per-file replacement counts; every judgment call where the glossary was ambiguous;
the acceptance-command outputs; any sentence flagged instead of rewritten.

## Post-report note (delegating agent, 2026-10-27)

The purge landed 2026-10-27 (subagent execution; delegating-agent verification:
tracked grep 0, probe-17 grep 0, build green, 76 passed / 0 failed across 10
suites, no `.stderr` touched, probe-17 line counts and all 11 verdicts unchanged,
frozen zones untouched by mtime). The verb was load-bearing code, not just prose:
the level-bound plan enum, its field, the printer fn, the where-clause helper, and
five test-fn names all carried it — renamed to bound(s)-derived spellings
(`LevelBound`, `bounds`, `bound()`, `bounds_where`, `push_max_bound`,
`max_bound_needed`; old names in this commit's diff). This doc was redacted after
the subagent's report (see **Why**) so the tracked-file grep holds with the doc
committed; the subagent's original dispatch version (unredacted glossary) is
visible in the session transcript, not in the repo.