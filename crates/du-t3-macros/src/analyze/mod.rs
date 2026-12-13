//! Purely local, syntactic analysis utilities: telescope classification,
//! bottom-up call/apply obligation collection, transitive capture closure,
//! `let`-binding and scope substitution, bound rewriting, `zenum` constructor
//! view extraction, inline struct-literal recognition, ATB index-bound
//! inference, scrutinee resolution, arm-field bound mapping, and the `Self`
//! receiver sugar of `impl Dom` associated `zfn`s.
//!
//! The modules here depend on `tokens`, `syntax`, `convention`, and
//! `diagnostics` only: they never reach into `parse` or `emit`.

mod calls;
mod capture;
mod ctor;
mod inline_lit;
mod receiver;
mod rewrite;
mod scrut;
mod telescope;

pub use calls::{
    Oblig, collect_calls, collect_self_call_args, dedup_obligs, rewrite_direct_calls,
};
pub use capture::{
    capture_closure, capture_lifetimes, scan_body, scan_match, scan_match_arms_and_ty,
    scan_struct_lit, token_occurs,
};
pub use ctor::{CtorView, ctor_view};
pub use inline_lit::recognize_inline_struct_lit;
pub use receiver::{desugar_associated, first_receiver_span, first_receiver_span_body};
pub use rewrite::{
    apply_sigma, rewrite_scope, rewrite_self, subst_idents, subst_lets, subst_param,
};
pub use scrut::{
    ScrutType, arm_field_bound, has_interface, is_recursive_arm_field, is_self_astrait,
    qual_trait_of_bound, resolve_scrut, scrut_has_elim_no_atbs, split_scrut_type,
    strip_astrait_atbs, strip_scrut_atb_bounds,
};
pub use telescope::{
    Receiver, fn_forward, fn_generic_params, fn_has_generics, fn_mentions_self, is_type_bound,
    partition_telescope, receiver_of, split_generic_params, split_pat_args,
};
