// T4 negative 1 — the CLOSURE (probe-03's capture): a downstream
// `impl List::AsTrait for Rogue` must die on the unmet sealed supertrait
// `Gate` — E0277, with rustc's sealed-trait note enumerating the legal
// impls. `List::AsTrait` is emitted by the corpus's `dtt!` block (the
// macro-emitted golden shape: `Gate: sealed::Seal`, `sealed` private to
// the domain module). The ATBs are provided so the closure diagnostic
// fires alone.

pub struct Rogue;
struct TInt;
impl dtt::Type<dtt::L0> for TInt {}

impl dtt_corpus::List::AsTrait for Rogue {
    type U = dtt::L0;
    type T = TInt;
}

fn main() {}
