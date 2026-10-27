//! PHASE 4 (the zfn slice) — the plan printer (T6). The probe-16 Concat
//! subscription (the witness-in-record design, spelling 2), stamped
//! verbatim in shape — every decision was made in `analyze/match.rs` and
//! landed in the plan; this file only stamps the template (full_project
//! §`dtt-macros`):
//!
//! - the body-minted motive key: `pub struct M; impl {Decl}::TypeMotive
//!   for M {}` (the phantom key's witness for THIS body — the Pi has one
//!   intro form, so no ceremony);
//! - the input record: `pub struct InputRec<{fields}>` + the
//!   `{Decl}::formation::Domain<{coords}>` impl (the restated term
//!   telescope);
//! - the arms — `Arm__{Ctor}` handlers owning THREE impls each: the kernel
//!   `dtt::TypeFamily` hook (`InU`/`OutU` at the scrutinee's level), the
//!   DOMAIN hook (`{Domain}::elim::TypeFamily<{Ctor} point>` with the
//!   total-space fiber — some_thoughts step (b), the motive GAT bounds
//!   demand it), and the DECL family (`{Decl}::TypeFamily<{coords},
//!   InputRec<{ctor point}, {caps}>>` — the RHS lives HERE, `type Out`),
//!   the recursive arms carrying the RECURSION CLAUSE
//!   `where InputRec<{call args}>: {Decl}::TypeMotiveDomain<{coords}, M>`
//!   (the p07/p08 absorber, assumed abstract, cascading concretely);
//! - the ctor-keyed TMD impls — `type TypeInd = Arm__{Ctor}<..>`,
//!   mirroring the motive GAT values — the recursive ones carrying the
//!   **p16 CASCADE BOUND** (the TypeInd ATB bound check needs the family
//!   impl, whose clause is unprovable at abstract points; rustc suggests
//!   exactly the clause — err-pos-pass1-specform.txt);
//! - the scrutinee's motive — `Capture<{coords}, {caps}>` wrapped by
//!   `CapMotive<C>`, the **E0046 exhaustiveness witness** (the GATs
//!   mirror the arm list — a missing arm detonates HERE), its recursive
//!   GATs carrying `IH_{Binding}` (law 5) as GAT params;
//! - the subscription: `Body<{coords}>` + `impl {Decl}::Interface` with
//!   `type M = M;` and `Compute` the DOUBLE PROJECTION — total by
//!   construction (the GAT param bound elaborates, law 16; the TMD/family
//!   ATB bounds are implied, law 18 — §8a's wall is dead) — plus
//!   `Fn = Lambda<Body>` and `Apply` (β).

use std::collections::BTreeSet;

use proc_macro2::{Ident, Span, TokenStream};
use quote::quote_spanned;

use crate::convention::{self, carrier, kernel, minted, modules, traits};
use crate::emit::shared;
use crate::emit::spans;
use crate::plan::zfn::{ZfnArm, ZfnClause, ZfnPlan, ZfnRhs};
use crate::plan::zstruct::SiteBound;

/// The zfn emission — `plan -> TokenStream`, nothing else.
pub(crate) fn emit(plan: &ZfnPlan) -> TokenStream {
    let span = plan.span;
    let name = &plan.name;

    // the imports: the carrier, the kernel names the bounds spell
    // unqualified, the domains (the scrutinee's, the decl, every domain a
    // binding or the RHS mentions — the analysis's import set).
    let core = convention::ident(carrier::CORE, span);
    let marker = convention::ident(carrier::MARKER, span);
    let phantom = convention::ident(carrier::PHANTOM_DATA, span);
    let phantom_use = quote_spanned! { span => use #core::#marker::#phantom; };
    let kernel_use = {
        let names = kernel_imports(plan);
        let refs: Vec<&str> = names.iter().map(|s| s.as_str()).collect();
        shared::dtt_use(&refs, span)
    };
    let crate_kw = convention::ident(convention::user::CRATE, span);
    let domain_uses = plan.imports.iter().map(|d| {
        let dspan = d.span();
        quote_spanned! { dspan => use #crate_kw :: #d ; }
    });

    let motive_key = key_item(plan);
    let record = record_items(plan);
    let arms = arms_items(plan);
    let tmd = tmd_items(plan);
    let witness = witness_items(plan);
    let subscription = subscription_items(plan);

    spans::item(
        span,
        quote_spanned! { span =>
            // Domain modules are PascalCase (the convention: `Concat`) and
            // the minted handler (`Arm__Nil`) / `IH_` names keep the probes'
            // spellings — the probes ran under file-level allows.
            #[allow(non_snake_case)]
            #[allow(non_camel_case_types)]
            pub mod #name {
                #phantom_use
                #kernel_use
                #(#domain_uses)*
                #motive_key
                #record
                #arms
                #tmd
                #witness
                #subscription
            }
        },
    )
}

// ── the small stamps ──

/// The plain coord names — `U, T` (the generics/param sites).
fn coord_names(plan: &ZfnPlan) -> Vec<Ident> {
    plan.coords.iter().map(|c| c.name.clone()).collect()
}

/// `{name}: {bound}` — one generics entry.
fn generic_entry(name: &Ident, bound: &SiteBound) -> TokenStream {
    let b = shared::bound_tokens(bound);
    quote_spanned! { name.span() => #name : #b }
}

/// `<{entries}>` — a generics list (empty ⇒ no brackets).
fn generics(entries: &[TokenStream], span: Span) -> TokenStream {
    if entries.is_empty() {
        TokenStream::new()
    } else {
        quote_spanned! { span => <#(#entries),*> }
    }
}

/// `<{names}>` — a bare generics list of plain params (empty ⇒ none).
fn bare_generics(names: &[Ident]) -> TokenStream {
    if names.is_empty() {
        TokenStream::new()
    } else {
        let span = names[0].span();
        quote_spanned! { span => <#(#names),*> }
    }
}

/// `Name<{args}>` — an applied path from plan data.
fn applied(head: &Ident, args: &[TokenStream], span: Span) -> TokenStream {
    if args.is_empty() {
        quote_spanned! { span => #head }
    } else {
        quote_spanned! { span => #head <#(#args),*> }
    }
}

/// The arm handler's generic params, in emission order: the capture shape
/// (the coords + the non-matched fields) then the ctor's pattern bindings
/// (p16:390 — `Arm__Cons<U, T, L2, Head, Tail>`).
fn arm_params(plan: &ZfnPlan, arm: &ZfnArm) -> Vec<Ident> {
    plan.captures()
        .into_iter()
        .chain(arm.bindings.iter().map(|b| b.name.clone()))
        .collect()
}

/// The coord + capture generics entries — `<U: Univ, T: Type<U>, L2:
/// List::AsTrait<U = U, T = T>>` (the captures are the non-scrutinee
/// fields; their bounds are their fields').
fn coord_capture_entries(plan: &ZfnPlan) -> Vec<TokenStream> {
    let mut entries: Vec<TokenStream> = plan
        .coords
        .iter()
        .map(|c| generic_entry(&c.name, &c.param_bound))
        .collect();
    for f in plan.fields.iter().filter(|f| !f.scrutinee) {
        entries.push(generic_entry(&f.name, &f.bound));
    }
    entries
}

/// The arm's fully-bounded generics (`<U: Univ, T: Type<U>, L2:
/// List::AsTrait<..>, Head: TypeCheck<T>, Tail: List::AsTrait<..>>`) — the
/// coords, the captures, the ctor's bindings, all bounded (the family/TMD
/// impls, the domain hook).
fn arm_generics(plan: &ZfnPlan, arm: &ZfnArm) -> TokenStream {
    let mut entries = coord_capture_entries(plan);
    for b in &arm.bindings {
        entries.push(generic_entry(&b.name, &b.bound));
    }
    generics(&entries, arm.span)
}

/// The arm's kernel-hook generics — the coords and captures bounded, the
/// ctor's bindings BARE (p16:391 — `<U: Univ, T: Type<U>, L2:
/// List::AsTrait<U = U, T = T>, Head, Tail>`; the hook's ATBs need no more).
fn arm_hook_generics(plan: &ZfnPlan, arm: &ZfnArm) -> TokenStream {
    let mut entries = coord_capture_entries(plan);
    for b in &arm.bindings {
        let n = &b.name;
        entries.push(quote_spanned! { n.span() => #n });
    }
    generics(&entries, arm.span)
}

/// The scrutinee's level (its leading coord value — the domain AsTrait's
/// `U`), as tokens: the arms' kernel-hook `InU`/`OutU` value.
fn level_tokens(plan: &ZfnPlan) -> TokenStream {
    rhs_tokens(&plan.scrutinee.coord_values[0], plan)
}

/// The ctor point — `{Domain}::{Ctor}<{coord values}, {bindings}>` (the
/// arm's elimination point; the ctor inherits the scrutinee's coords).
fn ctor_point(plan: &ZfnPlan, arm: &ZfnArm) -> ZfnRhs {
    let span = arm.span;
    let mut args: Vec<ZfnRhs> = plan.scrutinee.coord_values.clone();
    args.extend(arm.bindings.iter().map(|b| ZfnRhs::Path {
        segments: vec![b.name.clone()],
        args: Vec::new(),
        span: b.name.span(),
    }));
    ZfnRhs::Path {
        segments: vec![plan.scrutinee.domain.clone(), arm.ctor.clone()],
        args,
        span,
    }
}

/// The `InputRec` application at an arm's point — per field: the scrutinee
/// slot carries the ctor point, the rest carry the field name (the
/// capture): `InputRec<List::Nil<U, T>, L2>` (p16:385).
fn input_rec_at(plan: &ZfnPlan, point: &ZfnRhs) -> TokenStream {
    let span = point.span();
    let input_rec = convention::ident(minted::INPUT_REC, span);
    let args: Vec<TokenStream> = plan
        .fields
        .iter()
        .map(|f| {
            if f.scrutinee {
                rhs_tokens(point, plan)
            } else {
                let n = &f.name;
                quote_spanned! { n.span() => #n }
            }
        })
        .collect();
    applied(&input_rec, &args, span)
}

/// One recursion clause — `{InputRec app}: {Decl}::TypeMotiveDomain<{coords}, M>`
/// (the absorber; assumed at the arm's family impl AND its TMD impl — the cascade).
fn clause_tokens(clause: &ZfnClause, plan: &ZfnPlan) -> TokenStream {
    let span = clause.span;
    let decl = &plan.decl;
    let tmd = convention::ident(traits::TYPE_MOTIVE_DOMAIN, span);
    let m = convention::ident(minted::M, span);
    let coords = param_tokens(&coord_names(plan));
    let rec = {
        let input_rec = convention::ident(minted::INPUT_REC, span);
        let args: Vec<TokenStream> = clause.args.iter().map(|a| rhs_tokens(a, plan)).collect();
        applied(&input_rec, &args, span)
    };
    quote_spanned! { span => #rec : #decl :: #tmd <#(#coords),*, #m> }
}

/// `where {clause}, {clause}` — the clause set (the absorbers / the
/// cascade bound); empty when the arm has no recursive calls.
fn clauses_where(arm: &ZfnArm, plan: &ZfnPlan) -> TokenStream {
    if arm.clauses.is_empty() {
        TokenStream::new()
    } else {
        let clauses: Vec<TokenStream> = arm.clauses.iter().map(|c| clause_tokens(c, plan)).collect();
        quote_spanned! { arm.span => where #(#clauses),* }
    }
}

/// Plain param tokens — `#name` per ident.
fn param_tokens(params: &[Ident]) -> Vec<TokenStream> {
    params
        .iter()
        .map(|p| quote_spanned! { p.span() => #p })
        .collect()
}

// ── the RHS printer (the plan's resolved tree) ──

/// Print a resolved RHS node — the `type Out` value and every nested expr.
pub(crate) fn rhs_tokens(r: &ZfnRhs, plan: &ZfnPlan) -> TokenStream {
    let span = r.span();
    match r {
        ZfnRhs::Path { segments, args, .. } => {
            let p = shared::path(segments, span);
            if args.is_empty() {
                p
            } else {
                let args: Vec<TokenStream> = args.iter().map(|a| rhs_tokens(a, plan)).collect();
                quote_spanned! { span => #p <#(#args),*> }
            }
        }
        // the recursive fiber — the double projection over the call's
        // `InputRec` application (p16:414-416): total by construction (the
        // clause carries `InputRec<{args}>: TMD<..>`, assumed abstract).
        ZfnRhs::Ih(ih) => {
            let decl = &plan.decl;
            let tmd = convention::ident(traits::TYPE_MOTIVE_DOMAIN, span);
            let family = convention::ident(traits::TYPE_FAMILY, span);
            let type_ind = convention::ident(traits::TYPE_IND, span);
            let out = convention::ident(traits::OUT, span);
            let m = convention::ident(minted::M, span);
            let coords = param_tokens(&coord_names(plan));
            let rec = {
                let input_rec = convention::ident(minted::INPUT_REC, span);
                let args: Vec<TokenStream> = ih.args.iter().map(|a| rhs_tokens(a, plan)).collect();
                applied(&input_rec, &args, span)
            };
            quote_spanned! { span =>
                < < #rec as #decl :: #tmd <#(#coords),*, #m> > :: #type_ind
                    as #decl :: #family <#(#coords),*, #rec> > :: #out
            }
        }
    }
}

// ── the kernel import scan ──

/// The kernel names the module's bounds spell UNQUALIFIED (the bound
/// CHAIN heads — `Univ`, `Type`, `TypeCheck`), sorted (the golden's import
/// style: `use crate::univ::{Type, TypeCheck, Univ}`). Bound ARGS print
/// verbatim (plain names / `dtt::Lx`-qualified paths) — never imported.
fn kernel_imports(plan: &ZfnPlan) -> Vec<String> {
    let mut used: BTreeSet<String> = BTreeSet::new();
    for c in &plan.coords {
        scan_bound(&c.param_bound, &mut used);
    }
    for f in &plan.fields {
        scan_bound(&f.bound, &mut used);
    }
    for arm in &plan.arms {
        for b in &arm.bindings {
            scan_bound(&b.bound, &mut used);
        }
    }
    used.into_iter().collect()
}

fn scan_bound(b: &SiteBound, out: &mut BTreeSet<String>) {
    for link in &b.chain {
        if link.len() == 2 && link[0].to_string() == kernel::CRATE {
            out.insert(link[1].to_string());
        }
    }
}

// ── the items ──

/// `pub struct M; impl {Decl}::TypeMotive for M {}` — the body-minted
/// motive key (the phantom key's witness for THIS body, p16:357).
fn key_item(plan: &ZfnPlan) -> TokenStream {
    let span = plan.span;
    let m = convention::ident(minted::M, span);
    let decl = &plan.decl;
    let type_motive = convention::ident(traits::TYPE_MOTIVE, span);
    spans::item(
        span,
        quote_spanned! { span =>
            pub struct #m;
            impl #decl :: #type_motive for #m {}
        },
    )
}

/// `pub struct InputRec<{fields}>` + the `{Decl}::formation::Domain<{coords}>`
/// impl (the restated term telescope as the record, p16:361-367).
fn record_items(plan: &ZfnPlan) -> TokenStream {
    let span = plan.span;
    let phantom = convention::ident(carrier::PHANTOM_DATA, span);
    let input_rec = convention::ident(minted::INPUT_REC, span);
    let field_names: Vec<Ident> = plan.fields.iter().map(|f| f.name.clone()).collect();
    let field_generics = bare_generics(&field_names);
    let carrier = shared::carrier_ty(&field_names, span);
    let struct_item = spans::item(
        span,
        quote_spanned! { span =>
            pub struct #input_rec #field_generics (#phantom < #carrier >);
        },
    );

    // the Domain impl: the coords then the fields, all bounded, the ATBs
    // forwarding each field (`type L1 = L1;`).
    let decl = &plan.decl;
    let formation_m = convention::ident(modules::FORMATION, span);
    let domain = convention::ident(traits::DOMAIN, span);
    let mut entries: Vec<TokenStream> = plan
        .coords
        .iter()
        .map(|c| generic_entry(&c.name, &c.param_bound))
        .collect();
    for f in &plan.fields {
        entries.push(generic_entry(&f.name, &f.bound));
    }
    let impl_generics = generics(&entries, span);
    let domain_app = {
        let d = applied(&domain, &param_tokens(&coord_names(plan)), span);
        quote_spanned! { span => #formation_m :: #d }
    };
    let self_ty = applied(&input_rec, &param_tokens(&field_names), span);
    let atbs = plan
        .fields
        .iter()
        .map(|f| {
            let n = &f.name;
            quote_spanned! { n.span() => type #n = #n; }
        })
        .collect::<TokenStream>();
    let impl_item = spans::item(
        span,
        quote_spanned! { span =>
            impl #impl_generics #decl :: #domain_app for #self_ty {
                #atbs
            }
        },
    );
    quote_spanned! { span => #struct_item #impl_item }
}

/// One arm's items — the handler struct + its three impls (the kernel
/// hook, the domain hook, the decl family with the RHS + the clauses).
fn arm_item(plan: &ZfnPlan, arm: &ZfnArm) -> TokenStream {
    let span = arm.span;
    let phantom = convention::ident(carrier::PHANTOM_DATA, span);
    let params = arm_params(plan, arm);
    let arm_name = convention::minted::arm(&arm.ctor.to_string(), span);
    let carrier = shared::carrier_ty(&params, span);
    let params_generics = bare_generics(&params);
    let param_apps = param_tokens(&params);
    let self_ty = applied(&arm_name, &param_apps, span);
    let point = ctor_point(plan, arm);
    let struct_item = spans::item(
        span,
        quote_spanned! { span =>
            pub struct #arm_name #params_generics (#phantom < #carrier >);
        },
    );

    // the kernel hook: `dtt::TypeFamily for Arm__{Ctor}` with InU/OutU at
    // the scrutinee's level (p16:371/391 — the ctor's bindings BARE here).
    let dtt = convention::ident(kernel::CRATE, span);
    let kfamily = convention::ident(kernel::TYPE_FAMILY, span);
    let in_u = convention::ident(kernel::IN_U, span);
    let out_u = convention::ident(kernel::OUT_U, span);
    let hook_generics = arm_hook_generics(plan, arm);
    let level = level_tokens(plan);
    let hook_item = spans::item(
        span,
        quote_spanned! { span =>
            impl #hook_generics #dtt :: #kfamily for #self_ty {
                type #in_u = #level;
                type #out_u = #level;
            }
        },
    );

    // the domain hook: `{Domain}::elim::TypeFamily<{ctor point}>` with the
    // total-space fiber (some_thoughts step (b); the motive GAT bounds
    // demand it — p16:378/398).
    let domain = &plan.scrutinee.domain;
    let elim_m = convention::ident(modules::ELIM, span);
    let hook_family = convention::ident(traits::TYPE_FAMILY, span);
    let dfiber = convention::ident(kernel::TYPE_ATB, span);
    let family_generics = arm_generics(plan, arm);
    let point_tokens = rhs_tokens(&point, plan);
    let fiber = {
        let as_type = convention::ident(traits::AS_TYPE, span);
        let args: Vec<TokenStream> = plan
            .scrutinee
            .coord_values
            .iter()
            .map(|v| rhs_tokens(v, plan))
            .collect();
        quote_spanned! { span => #domain :: #as_type <#(#args),*> }
    };
    let domain_item = spans::item(
        span,
        quote_spanned! { span =>
            impl #family_generics #domain :: #elim_m :: #hook_family < #point_tokens >
                for #self_ty
            {
                type #dfiber = #fiber;
            }
        },
    );

    // the decl family: the RHS lives HERE (`type Out`), the recursion
    // clauses acting as the absorbers (p16:384/407).
    let decl = &plan.decl;
    let decl_family = convention::ident(traits::TYPE_FAMILY, span);
    let out = convention::ident(traits::OUT, span);
    let coords = param_tokens(&coord_names(plan));
    let rec_at_point = input_rec_at(plan, &point);
    let where_clause = clauses_where(arm, plan);
    let rhs = rhs_tokens(&arm.rhs, plan);
    let family_item = spans::item(
        span,
        quote_spanned! { span =>
            impl #family_generics #decl :: #decl_family <#(#coords),*, #rec_at_point>
                for #self_ty
            #where_clause
            {
                type #out = #rhs;
            }
        },
    );

    quote_spanned! { span => #struct_item #hook_item #domain_item #family_item }
}

/// The arms — one item group per ctor, in arm order (p16:370-417).
fn arms_items(plan: &ZfnPlan) -> TokenStream {
    let mut out = TokenStream::new();
    for arm in &plan.arms {
        out.extend(arm_item(plan, arm));
    }
    out
}

/// The ctor-keyed TMD impls — `type TypeInd = Arm__{Ctor}<..>`, mirroring
/// the motive GAT values; the recursive arms carry the CASCADE BOUND (the
/// same clause set — the TypeInd ATB bound check needs the family impl,
/// p16:420-436).
fn tmd_items(plan: &ZfnPlan) -> TokenStream {
    let span = plan.span;
    let decl = &plan.decl;
    let tmd = convention::ident(traits::TYPE_MOTIVE_DOMAIN, span);
    let type_ind = convention::ident(traits::TYPE_IND, span);
    let m = convention::ident(minted::M, span);
    let coords = param_tokens(&coord_names(plan));

    let mut out = TokenStream::new();
    for arm in &plan.arms {
        let a_span = arm.span;
        let generics = arm_generics(plan, arm);
        let point = ctor_point(plan, arm);
        let self_rec = input_rec_at(plan, &point);
        let where_clause = clauses_where(arm, plan);
        let arm_app = {
            let arm_name = convention::minted::arm(&arm.ctor.to_string(), a_span);
            applied(&arm_name, &param_tokens(&arm_params(plan, arm)), a_span)
        };
        out.extend(spans::item(
            a_span,
            quote_spanned! { a_span =>
                impl #generics #decl :: #tmd <#(#coords),*, #m> for #self_rec
                #where_clause
                {
                    type #type_ind = #arm_app;
                }
            },
        ));
    }
    out
}

/// The scrutinee's motive — `Capture<{coords}, {caps}>` + `CapMotive<C>` +
/// the `{Domain}::elim::TypeMotive<{coord values}>` impl with one GAT per
/// arm (the E0046 EXHAUSTIVENESS WITNESS — a missing arm detonates here;
/// nothing consumes it: the arms implement the decl family directly,
/// p16:442-451).
fn witness_items(plan: &ZfnPlan) -> TokenStream {
    let span = plan.scrutinee.span;
    let phantom = convention::ident(carrier::PHANTOM_DATA, span);
    let capture = convention::ident(minted::CAPTURE, span);
    let cap_motive = convention::ident(minted::CAP_MOTIVE, span);
    let cap_param = convention::ident(minted::CAP_PARAM, span);

    // Capture<{coords ++ captures}> — the FIXED coords are carried by it (the
    // scrutinee is bound by the match and does not, p16:440).
    let capture_params: Vec<Ident> = plan.captures();
    let capture_carrier = shared::carrier_ty(&capture_params, span);
    let capture_generics = bare_generics(&capture_params);
    let capture_item = spans::item(
        span,
        quote_spanned! { span =>
            pub struct #capture #capture_generics (#phantom < #capture_carrier >);
        },
    );

    // CapMotive<C> — the wrapper (the motive's own param).
    let cap_item = spans::item(
        span,
        quote_spanned! { span =>
            pub struct #cap_motive < #cap_param > (
                #phantom < fn () -> #cap_param >
            );
        },
    );

    // the motive impl: the coords + captures as generics (bounded), the
    // motive head over the scrutinee's coord values, one GAT per arm —
    // the bindings + `IH_{binding}` as GAT params, the values at the arms.
    let domain = &plan.scrutinee.domain;
    let elim_m = convention::ident(modules::ELIM, span);
    let motive = convention::ident(traits::TYPE_MOTIVE, span);
    let impl_generics = generics(&coord_capture_entries(plan), span);
    let motive_head = {
        let args: Vec<TokenStream> = plan
            .scrutinee
            .coord_values
            .iter()
            .map(|v| rhs_tokens(v, plan))
            .collect();
        let m = applied(&motive, &args, span);
        quote_spanned! { span => #domain :: #elim_m :: #m }
    };
    let cap_app = {
        let cap = applied(&capture, &param_tokens(&capture_params), span);
        quote_spanned! { span => #cap_motive < #cap > }
    };

    let mut gats = TokenStream::new();
    for arm in &plan.arms {
        let a_span = arm.span;
        let gat_name = &arm.ctor;
        // the GAT params: the ctor's bindings + `IH_{binding}` per recursive
        // binding (law 5 — the domain motive machinery's param shape).
        let mut gat_params: Vec<TokenStream> = arm
            .bindings
            .iter()
            .map(|b| generic_entry(&b.name, &b.bound))
            .collect();
        for b in arm.bindings.iter().filter(|b| b.recursive) {
            let ih = convention::minted::ih(&b.name.to_string(), b.name.span());
            let hook = convention::ident(traits::TYPE_FAMILY, b.name.span());
            let arg = &b.name;
            gat_params.push(
                quote_spanned! { b.name.span() =>
                    #ih : #domain :: #elim_m :: #hook < #arg >
                },
            );
        }
        let gat_list = if gat_params.is_empty() {
            TokenStream::new()
        } else {
            quote_spanned! { a_span => <#(#gat_params),*> }
        };
        // the GAT value: the arm handler at (coords ++ captures ++ bindings).
        let arm_name = convention::minted::arm(&arm.ctor.to_string(), a_span);
        let arm_app = applied(&arm_name, &param_tokens(&arm_params(plan, arm)), a_span);
        gats.extend(spans::item(
            a_span,
            quote_spanned! { a_span => type #gat_name #gat_list = #arm_app; },
        ));
    }

    // the `IH_` params are the convention's fixed rule (minted::IH); the
    // lint disagrees with the probes' spelling — the golden wins.
    let any_ih = plan
        .arms
        .iter()
        .any(|arm| arm.bindings.iter().any(|b| b.recursive));
    let allow = if any_ih {
        quote_spanned! { span => #[allow(non_camel_case_types)] }
    } else {
        TokenStream::new()
    };

    let motive_item = spans::item(
        span,
        quote_spanned! { span =>
            #allow
            impl #impl_generics #motive_head for #cap_app {
                #gats
            }
        },
    );

    quote_spanned! { span => #capture_item #cap_item #motive_item }
}

/// The subscription — `Body<{coords}>` + `impl {Decl}::Interface` with the
/// DOUBLE PROJECTION `Compute` (total by construction — the GAT param
/// bound elaborates, law 16; the TMD/family ATB bounds are implied, law
/// 18), plus `Fn = Lambda<Body>` and `Apply` (β — the call surface),
/// p16:454-468.
fn subscription_items(plan: &ZfnPlan) -> TokenStream {
    let span = plan.span;
    let phantom = convention::ident(carrier::PHANTOM_DATA, span);
    let body = convention::ident(minted::BODY, span);
    let decl = &plan.decl;
    let coords = coord_names(plan);
    let coord_tokens = param_tokens(&coords);

    // Body<{coords}> — the interface carrier (the golden's bounded param
    // list, p16:454: `pub struct Body<U: Univ, T: Type<U>>`).
    let body_carrier = shared::carrier_ty(&coords, span);
    let body_struct_generics = {
        let entries: Vec<TokenStream> = plan
            .coords
            .iter()
            .map(|c| generic_entry(&c.name, &c.param_bound))
            .collect();
        generics(&entries, span)
    };
    let body_generics = bare_generics(&coords);
    let body_item = spans::item(
        span,
        quote_spanned! { span =>
            pub struct #body #body_struct_generics (#phantom < #body_carrier >);
        },
    );

    // impl {Decl}::Interface for Body<{coords}> — the coords forwarded, the
    // minted M, and Compute the double projection.
    let interface = convention::ident(traits::INTERFACE, span);
    let m = convention::ident(minted::M, span);
    let compute = convention::ident(traits::COMPUTE, span);
    let tmd = convention::ident(traits::TYPE_MOTIVE_DOMAIN, span);
    let type_ind = convention::ident(traits::TYPE_IND, span);
    let family = convention::ident(traits::TYPE_FAMILY, span);
    let out = convention::ident(traits::OUT, span);
    let input = convention::ident(minted::INPUT, span);
    let iface_generics = {
        let entries: Vec<TokenStream> = plan
            .coords
            .iter()
            .map(|c| generic_entry(&c.name, &c.param_bound))
            .collect();
        generics(&entries, span)
    };
    let body_app = applied(&body, &coord_tokens, span);
    let coord_atbs = plan
        .coords
        .iter()
        .map(|c| {
            let n = &c.name;
            quote_spanned! { n.span() => type #n = #n; }
        })
        .collect::<TokenStream>();
    let iface_item = spans::item(
        span,
        quote_spanned! { span =>
            impl #iface_generics #decl :: #interface for #body_app {
                #coord_atbs
                type #m = #m;
                type #compute < #input : #decl :: #tmd <#(#coord_tokens),*, #m> > =
                    < < #input as #decl :: #tmd <#(#coord_tokens),*, #m> > :: #type_ind
                        as #decl :: #family <#(#coord_tokens),*, #input> > :: #out;
            }
        },
    );

    // Fn<{coords}> = {Decl}::Lambda<Body<{coords}>> — the passable alias.
    let fn_name = convention::ident(minted::FN, span);
    let lambda = convention::ident(traits::LAMBDA, span);
    let body_in_lambda = applied(&body, &coord_tokens, span);
    let fn_item = spans::item(
        span,
        quote_spanned! { span =>
            pub type #fn_name #body_generics = #decl :: #lambda < #body_in_lambda >;
        },
    );

    // Apply<{coords}, {fields}> — β (the E0091-safe spelling through the
    // record): `<Fn<{coords}> as {Decl}::AsTrait>::Compute<InputRec<{fields}>>`.
    let apply = convention::ident(minted::APPLY, span);
    let as_trait = convention::ident(traits::AS_TRAIT, span);
    let input_rec = convention::ident(minted::INPUT_REC, span);
    let field_tokens: Vec<TokenStream> = plan
        .fields
        .iter()
        .map(|f| {
            let n = &f.name;
            quote_spanned! { n.span() => #n }
        })
        .collect();
    let rec_app = applied(&input_rec, &field_tokens, span);
    let fn_app = applied(&fn_name, &coord_tokens, span);
    let apply_generics = bare_generics(
        &coords
            .iter()
            .chain(plan.fields.iter().map(|f| &f.name))
            .cloned()
            .collect::<Vec<_>>(),
    );
    let apply_item = spans::item(
        span,
        quote_spanned! { span =>
            pub type #apply #apply_generics =
                < #fn_app as #decl :: #as_trait > :: #compute < #rec_app >;
        },
    );

    quote_spanned! { span => #body_item #iface_item #fn_item #apply_item }
}