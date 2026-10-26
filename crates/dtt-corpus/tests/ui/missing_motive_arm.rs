// T4 negative 3 — the MOTIVE EXHAUSTIVENESS (the rework's "ensure the
// match is exhaustive", machine-checked): a `List::elim::TypeMotive` impl
// missing its ctor GATs is E0046 — the p13 verdict (motive style enforces
// exhaustiveness at the motive impl; p16's neg-missing-arm capture). The
// empty impl misses both `Nil` and `Cons` (the per-ctor GATs the emitted
// motive declares — coords as trait params, IH as GAT params).

use dtt_corpus::List;

struct TInt;
impl dtt::Type<dtt::L0> for TInt {}

struct M;
impl List::TypeMotive<dtt::L0, TInt> for M {}

fn main() {}
