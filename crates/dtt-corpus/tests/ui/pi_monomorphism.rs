// T5 negative — universe MONOMORPHISM (p14 neg3's verdict, on the p16
// scheme): one Interface impl = one level instantiation (Lean: "different
// instantiations create incompatible values"). The corpus's Concat
// subscription's `Body<L0, TInt>` declares U = L0 / T = TInt, so
// `Lambda<Body<L0, TInt>>`'s sole InferType blanket gives
// Type = ListBinOp::AsType<L0, TInt> — it CANNOT inhabit
// TypeCheck<AsType<L1, TE1>>. EXPECT: **E0271** (the projection
// unification failure), NOT E0277 — rustc discharges TypeCheck via
// unification with the sole InferType impl and reports the ATB-equality
// mismatch (FINDINGS §7c's neg3 verdict, tmp/probe-14/err-neg3.txt:
// "right reason, wrong code — expect E0271"). The positive control at the
// declared instantiation lives in the corpus's teeth (t_mono_positive);
// the L1-level base type is minted locally (strict levels bar
// cross-level nesting — p16's t-nesting ruling).

use dtt_corpus::{Concat, ListBinOp};

// a base type at L1, minted locally (as TInt is at L0):
struct TE1;
impl dtt::Type<dtt::L1> for TE1 {}

// neg: `Lambda<Body<L0, TInt>>: TypeCheck<AsType<L1, TE1>>` — the
// blanket's Type = AsType<L0, TInt> mismatches the wanted projection →
// E0271.
fn h<X: dtt::TypeCheck<ListBinOp::AsType<dtt::L1, TE1>>>() {}

fn main() {
    h::<ListBinOp::Lambda<Concat::Body<dtt::L0, dtt_corpus::TInt>>>();
}