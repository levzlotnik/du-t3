// T4 negative 2 — naming the SEAL PATH (probe-03's capture): `sealed` is
// private to the emitted domain module, so a downstream mention of
// `List::sealed::Seal` is E0603 — the domain root's `mod sealed` is the
// closure mechanism (emission law 1: all implants inside the module).

trait SealedByList: dtt_corpus::List::sealed::Seal {}

fn main() {}
