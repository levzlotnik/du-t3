// T6 negative — the FLIPPED WITNESSES (p16's pos-wrongtooth capture,
// ported to the corpus): the corpus teeth's β assertions are NON-VACUOUS —
// the computed values are fully normalized, so a flipped witness
// detonates. `Concat([3], [3]) = [3, 3]` (CAx), NOT `[]`;
// `Concat([], [3]) = [3]` (TCons), NOT `[]`. Both → **E0277** (the wrong
// type does not inhabit `Assert<the-wrong-thing>`), with the
// fully-normalized computed value printed in the diagnostic — the
// non-vacuity pin of the teeth.
#![allow(dead_code)]

use dtt_corpus::{Concat, TInt, TCons, TNil};

// Concat([3], [3]) = [3, 3], NOT the empty list:
fn bad_recursion() where Concat::Apply<dtt::L0, TInt, TCons, TCons>: dtt::Assert<TNil> {}
// Concat([], [3]) = [3], NOT the empty list:
fn bad_nil_arm() where Concat::Apply<dtt::L0, TInt, TNil, TCons>: dtt::Assert<TNil> {}

fn main() {}