//! Body lowering for `zfn`s, match arms, and compute blocks.

use proc_macro2::TokenStream;

use crate::analyze::recursion::rewrite_structural_self_calls;
use crate::analyze::{Oblig, dedup_obligs};
use crate::diagnostics::Error;
use crate::lower::carrier::{lower_block, lower_struct_lit, rewrite_inline_struct_lits};
use crate::lower::holes::rewrite_holes;
use crate::lower::match_::lower_nested_match;
use crate::lower::{Amb, LowerCtx};
use crate::syntax::{Body, LifetimeParam};

/// The lowered form of a `Body`: its resulting type expression, any bubbled
/// `{Fn}__CanCall` supertrait predicates (from inline struct literals, etc.),
/// and any extra non-`Self` obligations (`BelowPairProj`, etc.).
pub(crate) struct LoweredExpr {
    /// The lowered output expression.
    pub expr: TokenStream,
    /// Bubbled `{Fn}__CanCall<...>` supertrait predicates (in `Self` scope).
    pub cancalls: Vec<TokenStream>,
    /// Extra non-`Self` obligations in discovery order.
    pub obligs: Vec<Oblig>,
}

/// Lower any `Body` in `ambient` expecting result bound `ret_bound`.
pub(crate) fn lower_body(
    b: &Body,
    lifetimes: &[LifetimeParam],
    ambient: &[Amb],
    ret_bound: &TokenStream,
    ctx: &mut LowerCtx<'_>,
) -> Result<LoweredExpr, Error> {
    match b {
        Body::Expr(e) => {
            let lowered = rewrite_inline_struct_lits(e, lifetimes, ambient, ctx)?;
            let amb_pairs = Amb::as_pairs(ambient);
            let expr = rewrite_holes(&lowered.expr, lifetimes, &amb_pairs, ctx)?;
            let (expr, mut all) =
                rewrite_structural_self_calls(&expr, &ctx.self_call, &ctx.rec, ctx.domain_table);
            all.extend(lowered.obligs);
            Ok(LoweredExpr {
                expr,
                cancalls: lowered.cancalls,
                obligs: dedup_obligs(all),
            })
        }
        Body::Match(inner) => lower_nested_match(inner, lifetimes, ambient, ret_bound, ctx),
        Body::Lets(lets, tail) => {
            if lets.is_empty() {
                return lower_body(tail, lifetimes, ambient, ret_bound, ctx);
            }
            lower_block(lets, tail, lifetimes, ambient, ret_bound, ctx)
        }
        Body::StructLit(sl) => lower_struct_lit(sl, lifetimes, ambient, ctx),
        Body::Impossible(sp) => Err(Error::new(
            *sp,
            "du_t3::program!: impossible body `!` is only valid as a `match` arm (`Ctor<...> => !`)",
        )),
    }
}
