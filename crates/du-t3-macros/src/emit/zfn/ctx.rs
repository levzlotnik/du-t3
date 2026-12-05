//! The clause-function lowering context: the surface form (`zfn` vs `zfn as
//! Sig`), the per-module counters and child-module sink, the lowered-body
//! result, and the recursive signature used at self-call sites.

use proc_macro2::{Ident, TokenStream};
use quote::{format_ident, quote};

use crate::analyze::{
    collect_calls, collect_self_call_args, dedup_obligs, scrut_has_elim_no_atbs, split_scrut_type,
    subst_param, Oblig,
};
use crate::syntax::LifetimeParam;
use crate::tokens::app;

/// The surface form of an emitted clause-function.
#[derive(Clone)]
pub enum Form {
    /// A standalone `zfn`, lowering onto a local `Body`.
    Plain,
    /// A `zfn as Sig`, lowering onto the signature's `Eval` trait.
    AsSig(Vec<Ident>),
}

impl Form {
    /// Build the form from the parsed `zfn as Sig` path.
    pub fn from_sig(sig: &Option<Vec<Ident>>) -> Self {
        match sig {
            Some(segs) => Form::AsSig(segs.clone()),
            None => Form::Plain,
        }
    }

    /// The signature path segments, when this is a `zfn as Sig`.
    pub fn sig(&self) -> Option<&[Ident]> {
        match self {
            Form::Plain => None,
            Form::AsSig(segs) => Some(segs),
        }
    }
}

/// A lowered body form: its output expression and the obligations the
/// enclosing clause must carry. Minted child modules go to the `Lowering`
/// sink instead.
pub struct Lowered {
    /// The lowered output expression.
    pub expr: TokenStream,
    /// The body obligations, in discovery order.
    pub obligs: Vec<Oblig>,
}

/// Per-module lowering state: the minted child-module counters and the sink
/// collecting the child modules in emission order.
pub struct Lowering {
    block_counter: usize,
    match_counter: usize,
    struct_counter: usize,
    /// Child modules minted while lowering this module.
    pub mods: Vec<TokenStream>,
}

impl Lowering {
    /// A fresh lowering context for one module.
    pub fn new() -> Self {
        Self {
            block_counter: 0,
            match_counter: 0,
            struct_counter: 0,
            mods: Vec::new(),
        }
    }

    /// Mint the next nested match: its `(index, _match_k)` name pair.
    pub fn next_match(&mut self) -> (usize, Ident) {
        let k = self.match_counter + 1;
        self.match_counter = k;
        (k, format_ident!("_match_{}", k))
    }

    /// Mint the next compute block's `_block_k` name.
    pub fn next_block(&mut self) -> Ident {
        let k = self.block_counter;
        self.block_counter = k + 1;
        format_ident!("_block_{}", k)
    }

    /// Mint the next struct literal's `_struct_k` name.
    pub fn next_struct(&mut self) -> Ident {
        let k = self.struct_counter;
        self.struct_counter = k + 1;
        format_ident!("_struct_{}", k)
    }

    /// Append a minted child module to the sink.
    pub fn push_mod(&mut self, module: TokenStream) {
        self.mods.push(module);
    }
}

/// Signature info of the enclosing top-level `zfn` for instantiating its
/// `sig_obligs` at recursive self-call sites.
#[derive(Clone)]
pub struct Recursion {
    /// Top-level `zfn` module name.
    name: String,
    /// Top-level `zfn` lifetime parameters, for block and struct-literal
    /// captures.
    pub lifetimes: Vec<LifetimeParam>,
    /// Top-level `zfn` telescope parameter names and optional base `AsTrait`
    /// bounds (for qualifying `Param::Assoc` when substituted with a compound
    /// type).
    params: Vec<(String, Option<TokenStream>)>,
    /// Top-level `zfn` signature obligations (from its param and return bounds).
    obligs: Vec<Oblig>,
}

impl Recursion {
    /// Build the recursion signature of a top-level `zfn`.
    pub fn new(
        name: &Ident,
        lifetimes: &[LifetimeParam],
        telescope: &[(Ident, TokenStream)],
        obligs: Vec<Oblig>,
    ) -> Self {
        let params = telescope
            .iter()
            .map(|(n, b)| {
                let qual = split_scrut_type(b).map(|st| scrut_has_elim_no_atbs(&st));
                (n.to_string(), qual)
            })
            .collect();
        Self {
            name: name.to_string(),
            lifetimes: lifetimes.to_vec(),
            params,
            obligs,
        }
    }

    /// Instantiate `self.obligs` for every recursive call
    /// `SelfName::Call<args...>` appearing in `ts`.
    pub fn instantiate(&self, ts: &TokenStream) -> Vec<Oblig> {
        if self.obligs.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::new();
        let lifetime_count = self.lifetimes.len();
        for call_args in collect_self_call_args(ts, &self.name) {
            let args = if call_args.len() == self.params.len() + lifetime_count {
                &call_args[lifetime_count..]
            } else {
                &call_args[..]
            };
            if args.len() != self.params.len() {
                continue;
            }
            for ob in &self.obligs {
                let mut pred = ob.pred.clone();
                for ((pname, pqual), arg) in self.params.iter().zip(args.iter()) {
                    pred = subst_param(&pred, pname, arg, pqual.as_ref());
                }
                out.push(Oblig { pred });
            }
        }
        out
    }
}

/// Emit-facing view of a clause-function (top-level or nested `_match_k`).
pub struct FnKind {
    /// The surface form (`zfn` or `zfn as Sig`).
    pub form: Form,
    /// Lifetime parameters, emitted before type parameters.
    pub lifetimes: Vec<LifetimeParam>,
    /// Input telescope `(name, bound)` in declaration order.
    pub telescope: Vec<(Ident, TokenStream)>,
    /// Declared result bound.
    pub ret: TokenStream,
    /// Obligations derived from this module's own parameter and return bounds
    /// (callee calls in the signature).
    pub sig_obligs: Vec<Oblig>,
    /// Explicit user `where` predicates of the top-level `zfn`, together with
    /// the callee obligations of the calls they mention (empty for minted
    /// child modules, whose callers already carry them). Unlike telescope and
    /// return obligations they always ride each clause, in scrutinee-substituted
    /// form, so the predicates stay well-formed there.
    pub user_obligs: Vec<Oblig>,
    /// Enclosing top-level `zfn` signature for self-call obligation instantiation.
    pub recursion: Recursion,
}

impl FnKind {
    /// All signature obligations (derived, then explicit), deduplicated.
    pub fn all_sig_obligs(&self) -> Vec<Oblig> {
        let mut all = self.sig_obligs.clone();
        all.extend(self.user_obligs.iter().cloned());
        dedup_obligs(all)
    }
}

/// Collect signature obligations from parameter bounds and the return bound.
pub fn collect_sig_obligs(telescope: &[(Ident, TokenStream)], ret: &TokenStream) -> Vec<Oblig> {
    let mut out = Vec::new();
    for (_, b) in telescope {
        out.extend(collect_calls(b, telescope));
    }
    out.extend(collect_calls(ret, telescope));
    dedup_obligs(out)
}

/// Render the `Eval<Args...>` / `Sig::Eval<Args...>` trait application of a
/// clause head.
pub fn eval_path(form: &Form, args: &[TokenStream]) -> TokenStream {
    match form {
        Form::Plain => app(quote! { Eval }, args),
        Form::AsSig(segs) => {
            let sig = crate::tokens::path_ts(segs);
            app(quote! { #sig::Eval }, args)
        }
    }
}
