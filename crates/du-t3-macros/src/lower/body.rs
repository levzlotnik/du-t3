//! Body lowering: lowers any `Body` (direct expression, nested /
//! expression-scrutinee `match`, `let` compute block, struct literal) into an
//! expression plus obligations, minting helper child modules into `LowerCtx`.

use proc_macro2::{Ident, TokenStream};

use crate::analyze::{collect_calls, dedup_obligs, Oblig};
use crate::diagnostics::Error;
use crate::lower::carrier::{lower_block, lower_struct_lit, rewrite_inline_struct_lits};
use crate::lower::holes::rewrite_holes;
use crate::lower::match_::lower_nested_match;
use crate::lower::LowerCtx;
use crate::syntax::{Body, LifetimeParam};

/// The lowered form of a `Body`: its resulting type expression and the
/// obligations its enclosing impl must carry.
pub(crate) struct LoweredExpr {
    /// The lowered output expression.
    pub expr: TokenStream,
    /// Obligations in discovery order.
    pub obligs: Vec<Oblig>,
}

/// Lower any `Body` in `ambient` expecting result bound `ret_bound`.
pub(crate) fn lower_body(
    b: &Body,
    lifetimes: &[LifetimeParam],
    ambient: &[(Ident, TokenStream)],
    ret_bound: &TokenStream,
    ctx: &mut LowerCtx<'_>,
) -> Result<LoweredExpr, Error> {
    match b {
        Body::Expr(e) => {
            let lowered = rewrite_inline_struct_lits(e, lifetimes, ambient, ctx)?;
            let expr = rewrite_holes(&lowered.expr, lifetimes, ambient, ctx)?;
            let mut all = ctx.recursion.instantiate(&expr);
            all.extend(collect_calls(&expr, ambient));
            all.extend(lowered.obligs);
            Ok(LoweredExpr {
                expr,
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
