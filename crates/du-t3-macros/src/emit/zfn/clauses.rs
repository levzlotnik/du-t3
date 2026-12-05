//! One `Eval` clause per match arm, with the scrutinee parameter substituted
//! by the arm's constructor and the arm body lowered in the resulting scope.

use proc_macro2::{Ident, Span, TokenStream};
use quote::{quote, quote_spanned};

use crate::analyze::{
    dedup_obligs, scrut_has_elim_no_atbs, split_pat_args, split_scrut_type, subst_param,
    token_occurs, Oblig,
};
use crate::diagnostics::Error;
use crate::emit::render::{decls_with_lifetimes, impl_head_spanned, life_names, where_ts};
use crate::emit::zfn::ctx::{eval_path, FnKind, Lowering};
use crate::syntax::Arm;
use crate::tokens::{app, is_lifetime, path_ts};

/// Emit one clause impl for one match arm under `Body: Eval<AllArgs...>`.
pub fn emit_clause(
    kind: &FnKind,
    scrut_slot: Option<usize>,
    scrut_ty: &TokenStream,
    match_span: Span,
    arm: &Arm,
    ctx: &mut Lowering,
) -> Result<TokenStream, Error> {
    let scrut_parsed = split_scrut_type(scrut_ty).ok_or_else(|| {
        Error::new(
            match_span,
            "du_t3::program!: scrutinee type must be `Domain::AsTrait<...>`",
        )
    })?;
    let dom_has_elim_base = scrut_has_elim_no_atbs(&scrut_parsed);
    let (bare, typed) = split_pat_args(&arm.args);
    let telescope = &kind.telescope;

    let ctor_ts = path_ts(&arm.ctor);
    let mut ctor_args: Vec<TokenStream> = scrut_parsed
        .params
        .iter()
        .filter(|p| is_lifetime(p))
        .cloned()
        .collect();
    ctor_args.extend(bare.into_iter().filter(|t| !is_lifetime(t)));
    for (n, _) in &typed {
        ctor_args.push(quote! { #n });
    }
    let ctor_app = app(ctor_ts, &ctor_args);

    let scrut_ident_name = scrut_slot.map(|s| telescope[s].0.to_string());

    let others: Vec<(Ident, TokenStream)> = match scrut_slot {
        Some(s) => telescope
            .iter()
            .enumerate()
            .filter(|(slot, _)| *slot != s)
            .map(|(_, (n, b))| {
                let nb = match &scrut_ident_name {
                    Some(sn) => subst_param(b, sn, &ctor_app, Some(&dom_has_elim_base)),
                    None => b.clone(),
                };
                (n.clone(), nb)
            })
            .collect(),
        None => telescope.to_vec(),
    };

    let ret_subst = match &scrut_ident_name {
        Some(sn) => subst_param(&kind.ret, sn, &ctor_app, Some(&dom_has_elim_base)),
        None => kind.ret.clone(),
    };

    let all_generics: Vec<(Ident, TokenStream)> = typed.iter().cloned().chain(others.clone()).collect();
    let gen_decl = decls_with_lifetimes(&kind.lifetimes, &all_generics);

    let mut eval_args: Vec<TokenStream> = life_names(&kind.lifetimes);
    for (slot, (n, _)) in telescope.iter().enumerate() {
        if Some(slot) == scrut_slot {
            eval_args.push(ctor_app.clone());
        } else {
            eval_args.push(quote! { #n });
        }
    }

    let mut ambient: Vec<(Ident, TokenStream)> = others;
    ambient.extend(typed);
    let lowered = super::lower_body(&arm.body, kind, &ambient, &ret_subst, ctx)?;
    let out = lowered.expr;

    let mut obligs: Vec<Oblig> = Vec::new();
    for ob in &kind.sig_obligs {
        let mentions_scrut = scrut_ident_name
            .as_deref()
            .is_some_and(|sn| token_occurs(sn, &ob.pred));
        if !mentions_scrut {
            obligs.push(ob.clone());
        }
    }
    for ob in &kind.user_obligs {
        let pred = match &scrut_ident_name {
            Some(sn) => subst_param(&ob.pred, sn, &ctor_app, Some(&dom_has_elim_base)),
            None => ob.pred.clone(),
        };
        obligs.push(Oblig { pred });
    }
    obligs.extend(lowered.obligs);
    let obligs = dedup_obligs(obligs);

    let arm_span = arm.span;
    let head = impl_head_spanned(&gen_decl, arm_span);
    let where_clause = where_ts(&obligs);
    let out_item = quote_spanned! { arm.rhs_span => type Out = #out; };
    let eval_path = eval_path(&kind.form, &eval_args);
    Ok(quote_spanned! { arm_span =>
        #head #eval_path for Body #where_clause {
            #out_item
        }
    })
}
