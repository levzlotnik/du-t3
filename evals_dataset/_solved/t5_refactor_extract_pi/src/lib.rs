//! Refactor task: replace duplicated hardcoded `TList`/`TVec` traversals
//! with a first-class `decl zfn` Pi signature and generic combinators.

pub mod transforms;