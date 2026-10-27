//! The decl zfn plan — the emission IR (T5). Every decision is made here as
//! data: `analyze/telescope.rs` (the classification) + `analyze/level_fold.rs`
//! (the fold) resolve the surface into these types and `emit/decl_zfn.rs`
//! only prints (full_project §`dtt-macros`). The shape is the probe-16
//! ListBinOp emission (the coord-scheme Pi, spelling 2 — the
//! witness-in-record domain): `Domain` record, the RAW `InU` fold alias,
//! `AsType`/`AsTrait` (`Compute`), the phantom `TypeMotive`, the decl
//! `TypeFamily`, `TypeMotiveDomain` (+ `Sized` — law 19), `Interface`,
//! `Lambda` + its two blankets, `Apply`.

use proc_macro2::{Ident, Span};

use super::zstruct::{SiteBound, SiteExpr};

// ── the level fold ──

/// The raw `Max`/`Succ` fold tree — the `InU` alias body. **SYNTACTIC ONLY**:
/// the macro never normalizes the emitted fold (p16 §7e ruling 1 — rustc
/// reduces it; the reflexive `LMax` blanket is load-bearing, FINDINGS §1).
/// The tree's `Succ` variant exists for the bounds ledger (the legacy
/// bound-binder folds of p12/p14, law 8); the T5 parse rules — the COORD
/// rules — never mint one.
#[derive(Debug, Clone)]
pub enum LevelTree {
    /// A level parameter (a `Universe` coordinate).
    Param { name: Ident, span: Span },
    /// A kernel level constant — `dtt::Lx` (a `Type<L1>` coord's level).
    Const { name: &'static str, span: Span },
    /// `dtt::OfType<{inner}>` — the level of a member of another domain
    /// (`x: D::AsTrait<..>`, the codomain, `x: TypeCheck<Expr>`). rustc
    /// normalizes these through the domain's `InferUniv`; the fold never
    /// looks inside (syntactic only).
    OfType { inner: SiteExpr, span: Span },
    /// `dtt::Max<{lhs}, {rhs}>` — the fold's join node.
    Max(Box<LevelTree>, Box<LevelTree>),
    /// `dtt::Succ<{of}>` — the fold's successor node (the DEAD
    /// bound-binder rule's shape; ledger-only under the coord scheme).
    Succ(Box<LevelTree>),
}

impl LevelTree {
    /// The node's surface span (the minting span of the piece).
    pub fn span(&self) -> Span {
        match self {
            LevelTree::Param { span, .. }
            | LevelTree::Const { span, .. }
            | LevelTree::OfType { span, .. } => *span,
            LevelTree::Max(a, _) => a.span(),
            LevelTree::Succ(a) => a.span(),
        }
    }

    /// The canonical structural key — the dedup identity ("dedup identical
    /// expressions", some_thoughts.md) and the bounds ledger's equality.
    pub fn key(&self) -> String {
        match self {
            LevelTree::Param { name, .. } => name.to_string(),
            LevelTree::Const { name, .. } => format!("dtt::{name}"),
            LevelTree::OfType { inner, .. } => format!("dtt::OfType<{}>", site_key(inner)),
            LevelTree::Max(a, b) => format!("Max<{}, {}>", a.key(), b.key()),
            LevelTree::Succ(a) => format!("Succ<{}>", a.key()),
        }
    }

    /// The tree's free level parameters (the `Universe` coordinates it
    /// mentions) — the InU alias's law-4 arity check.
    pub fn mentions(&self, out: &mut Vec<String>) {
        match self {
            LevelTree::Param { name, .. } => {
                let n = name.to_string();
                if !out.contains(&n) {
                    out.push(n);
                }
            }
            LevelTree::Const { .. } => {}
            LevelTree::OfType { inner, .. } => site_mentions(inner, out),
            LevelTree::Max(a, b) => {
                a.mentions(out);
                b.mentions(out);
            }
            LevelTree::Succ(a) => a.mentions(out),
        }
    }
}

/// A where-clause obligation the emission must carry for the fold — the
/// bounds ledger (emission law 3). Computed per surviving node of the
/// LEDGER-NORMALIZED tree (law 8's macro-time analysis; the emitted fold
/// itself stays RAW). For the coord-scheme telescopes of T5 the ledger is
/// EMPTY (zero bounds, zero `LSucc` anywhere — p16's ListBinOp).
#[derive(Debug, Clone)]
pub enum LevelBound {
    /// `{rhs}: dtt::LMax<{lhs}>` — a surviving `Max<lhs, rhs>` node whose
    /// obligation rustc cannot discharge (param-vs-param — two distinct
    /// abstract levels never unify; `Max<A, B> = <B as LMax<A>>::Out`, mind
    /// the direction — p14's transposed-spelling falsifier).
    LMax { lhs: LevelTree, rhs: LevelTree, span: Span },
    /// `{of}: dtt::LSucc` — a surviving `Succ` node's evidence. In the mixed
    /// form (`Succ<Max<U, V>>`) this is the **assumed** abstract projection
    /// (`Max<U, V>: LSucc` — discharges at concrete levels, refuses
    /// L2-touching ones: the Girard cap relocated, p14 mixed).
    LSucc { of: LevelTree, span: Span },
}

impl LevelBound {
    /// The bound's canonical key — the ledger's identity (consumed by the
    /// unit tests' matrices).
    #[allow(dead_code)]
    pub fn key(&self) -> String {
        match self {
            LevelBound::LMax { lhs, rhs, .. } => format!("{}: dtt::LMax<{}>", rhs.key(), lhs.key()),
            LevelBound::LSucc { of, .. } => format!("{}: dtt::LSucc", of.key()),
        }
    }
}

/// The complete level fold: the RAW tree (the InU alias body, printed
/// verbatim — never pre-normalized) plus the bounds ledger.
#[derive(Debug)]
pub struct LevelFold {
    /// The raw tree — `pub type InU<..> = {tree};` (inert; rustc reduces it
    /// via the reflexive `LMax` blanket).
    pub tree: LevelTree,
    /// The where-clause obligations (law 3) — empty for the ListBinOp shape.
    pub bounds: Vec<LevelBound>,
}

// ── the telescope ──

/// One coordinate of the Pi — a `U: Universe` or `T: Type<U>` binder (p16
/// §7e ruling 1: universe-relevant args are carried by `AsTrait`/`Interface` as ATBs
/// and `AsType` as params, exactly like `List<U, T>`). `param_bound` is the
/// `AsType`-param/`Domain`-param/trait-param spelling; `atb_bound` the
/// AsTrait/Interface ATB-decl spelling (`Self::` mentions).
#[derive(Debug)]
pub struct PiCoord {
    pub name: Ident,
    pub span: Span,
    /// The AsType params / the Domain & decl-family trait params / the
    /// InU alias params (plain mentions).
    pub param_bound: SiteBound,
    /// The AsTrait/Interface ATB decls (`Self::` mentions).
    pub atb_bound: SiteBound,
}

/// One term arg — a record field of the `Domain` trait (`L1:
/// List::AsTrait<U = U, T = T>` / `H: TypeCheck<Expr>`), with its bound at
/// the Domain ATB-decl site (plain coord mentions — `Domain`'s params).
#[derive(Debug)]
pub struct PiField {
    pub name: Ident,
    pub span: Span,
    pub bound: SiteBound,
}

/// The codomain — `List::AsTrait<U = .., T = ..>` — resolved for its two
/// emission sites: the decl family's `type Out` bound (plain —
/// `TypeFamily`'s `U, T` are trait params) and the `Compute` GAT bounds
/// (`Self::` mentions — AsTrait/Interface). The codomain's level
/// contribution (`OfType<D::AsType<..>>` — some_thoughts.md's return row)
/// is carried by the fold tree, not this struct.
#[derive(Debug)]
pub struct PiCodomain {
    /// The `TypeFamily::Out` site (plain coord mentions).
    pub plain: SiteBound,
    /// The `AsTrait::Compute`/`Interface::Compute` site (`Self::` mentions).
    pub atb: SiteBound,
    pub span: Span,
}

/// The entire decl zfn emission as data — the probe-16 ListBinOp module
/// tree (the record, the raw fold, the formation/intro layers, the decl
/// family + the witnessed domain), filled by `analyze`, stamped by `emit`.
#[derive(Debug)]
pub struct DeclZfnPlan {
    pub name: Ident,
    pub span: Span,
    /// The coordinate telescope (`U: Universe`, `T: Type<U>`).
    pub coords: Vec<PiCoord>,
    /// The term-arg telescope (the `Domain` record's fields).
    pub fields: Vec<PiField>,
    /// The codomain, per-site resolved.
    pub codomain: PiCodomain,
    /// The level fold — the raw InU tree + the bounds ledger.
    pub fold: LevelFold,
}

// ── the structural keys (dedup + test identity; render-independent) ──

/// The canonical key of a resolved site expr — the OfType piece's inner
/// identity (a shared private helper of the fold).
pub(crate) fn site_key(e: &SiteExpr) -> String {
    match e {
        SiteExpr::Path { segments, args, .. } => {
            let path = segments
                .iter()
                .map(|s| s.to_string())
                .collect::<Vec<_>>()
                .join("::");
            if args.is_empty() {
                path
            } else {
                format!("{path}<{}>", args.iter().map(site_key).collect::<Vec<_>>().join(", "))
            }
        }
        SiteExpr::SelfMention { member, .. } => format!("Self::{}", member),
        SiteExpr::InterfaceProj { member, .. } => format!("<I as Interface>::{}", member),
        SiteExpr::AsTraitProj { member, via_super, .. } => {
            if *via_super {
                format!("<P as super::AsTrait>::{}", member)
            } else {
                format!("<D as AsTrait>::{}", member)
            }
        }
        SiteExpr::TraitProj { of, path, member, .. } => {
            let tr = path
                .iter()
                .map(|s| s.to_string())
                .collect::<Vec<_>>()
                .join("::");
            format!("<{} as {}>::{}", site_key(of), tr, member)
        }
    }
}

fn site_mentions(e: &SiteExpr, out: &mut Vec<String>) {
    match e {
        SiteExpr::Path { segments, args, .. } => {
            // a single-segment path is a coordinate/plain mention; the
            // segments of qualified paths (`crate::List::AsType`) are not.
            if segments.len() == 1 {
                let n = segments[0].to_string();
                if !out.contains(&n) {
                    out.push(n);
                }
            }
            for a in args {
                site_mentions(a, out);
            }
        }
        SiteExpr::SelfMention { member, .. } => {
            let n = member.to_string();
            if !out.contains(&n) {
                out.push(n);
            }
        }
        SiteExpr::InterfaceProj { member, .. } | SiteExpr::AsTraitProj { member, .. } => {
            let n = member.to_string();
            if !out.contains(&n) {
                out.push(n);
            }
        }
        // the trait path is a fixed kernel head (`dtt::InferType` — never
        // a coordinate) and the member is a guarded fixed name
        // (`check_pi_fixed` bars `Type`/`Univ` as telescope names), so only
        // the subject's mentions count.
        SiteExpr::TraitProj { of, .. } => site_mentions(of, out),
    }
}
