//! Purely local, syntactic analysis utilities: the 3-rule MLTT + NbE bound
//! convention, telescope classification, transitive capture closure,
//! `ComputeBlock` scope and `let` rewriting, `zenum` constructor view
//! extraction, inline struct-literal recognition, scrutinee resolution,
//! arm-field bound mapping, and the `Self` receiver sugar of `impl Dom`
//! associated `zfn`s.
//!
//! The modules here depend on `tokens`, `syntax`, `ir`, `convention`, and
//! `diagnostics` only: they never reach into `parse` or `emit`.

pub mod bounds;
pub(crate) mod cancall;
mod capture;
mod ctor;
mod inline_lit;
mod receiver;
pub(crate) mod recursion;
mod rewrite;
pub(crate) mod rust_rewrite;
mod scrut;
mod telescope;

pub use rust_rewrite::rewrite_rust_item;

pub use bounds::{
    BoundMode, Oblig, ValuePath, bound_implies_has_eval, bridge_dep_positional,
    canonical_field_bound, canonical_from_bound, dedup_obligs, dtt_bound_path,
    has_of_type_conjunct, has_value_conjunct, index_uses_def_eq, index_wf_pred, parse_of_type,
    parse_value_bound, split_where_pred, strip_value_atbs, translate_bound,
    translate_bound_with_retidx, translate_where_pred,
};
pub use capture::{
    capture_closure, capture_lifetimes, scan_body, scan_match, scan_match_arms_and_ty,
    scan_struct_lit, token_occurs,
};
pub use ctor::{CtorView, ctor_view};
pub use inline_lit::recognize_inline_struct_lit;
pub use receiver::{desugar_associated, first_receiver_span, first_receiver_span_body};
pub use rewrite::{
    apply_sigma, rewrite_let_assoc, rewrite_self, subst_idents, subst_param_with_indices,
};
pub use scrut::{
    ScrutAtb, ScrutType, arm_field_bounds, has_interface, is_recursive_arm_field, is_self_value,
    qual_trait_of_bound, resolve_scrut, scrut_canonical_bound, scrut_elim_no_atbs,
    scrut_intro_no_atbs, scrut_value_no_atbs, split_scrut_type, strip_scrut_atb_bounds,
};
pub use telescope::{
    Receiver, fn_forward, fn_generic_params, fn_has_generics, fn_mentions_self, is_type_bound,
    receiver_of, split_generic_params, split_pat_args,
};
