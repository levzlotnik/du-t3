//! Lowering for first-class function signatures (`decl zfn` -> `PiSigSpec`).

use quote::quote;

use crate::analyze::{Oblig, dedup_obligs, partition_telescope};
use crate::diagnostics::Error;
use crate::emit::oblig::user_where_obligs;
use crate::ir::{PiSigSpec, TypeParam};
use crate::lower::precond::{
    apply_self_map, extract_ret_spec, input_preds, named_self_map, selfify_param_bounds,
};
use crate::syntax::{DeclZfn, Param};

/// Lower one `decl zfn` item into `PiSigSpec` using real parameter names on
/// `Input` and `ReturnCheck`, with return-bound calls extracted for `CanCall`.
pub fn lower_decl_zfn(d: &DeclZfn) -> Result<PiSigSpec, Error> {
    let tel_pairs = Param::telescope(&d.args);
    let (targ_idents, other_pairs) = partition_telescope(&tel_pairs);
    let type_params: Vec<TypeParam> = targ_idents
        .iter()
        .map(|n| TypeParam {
            name: n.clone(),
            bound: Some(quote! { Type }),
        })
        .collect();
    let term_params: Vec<TypeParam> = other_pairs
        .iter()
        .map(|(n, b)| TypeParam {
            name: n.clone(),
            bound: (!b.is_empty()).then(|| b.clone()),
        })
        .collect();
    let all_params: Vec<TypeParam> = tel_pairs
        .iter()
        .map(|(n, b)| TypeParam {
            name: n.clone(),
            bound: (!b.is_empty()).then(|| b.clone()),
        })
        .collect();

    let self_map = named_self_map(&tel_pairs);
    let self_input_bounds = selfify_param_bounds(&tel_pairs, &self_map);
    let user_obligs = user_where_obligs(&tel_pairs, &d.where_preds)?;
    let input_plain_preds = input_preds(&tel_pairs, &user_obligs);
    let self_user_preds = dedup_obligs(
        user_obligs
            .iter()
            .map(|o| Oblig {
                pred: apply_self_map(&o.pred, &self_map),
            })
            .collect(),
    );
    let ret = extract_ret_spec(&d.ret, &self_map);

    Ok(PiSigSpec {
        name: d.name.clone(),
        span: d.name.span(),
        lifetimes: d.lifetimes.clone(),
        type_params,
        term_params,
        all_params,
        self_input_bounds,
        input_plain_preds,
        self_user_preds,
        ret,
    })
}
