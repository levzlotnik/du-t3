//! The zstruct plan — the emission IR (T3). Every decision is made here as
//! data: `analyze/telescope.rs` resolves the surface into these types and
//! `emit/zstruct.rs` only prints (full_project §`dtt-macros`: the plan layer
//! makes the emitter dumb). The shape is the p10 emission (tmp/probe-10/
//! pos.rs's `Schema`), so the IR is exactly what that template varies on:
//! coords, members, and the per-site spellings of every bound and expr.

use proc_macro2::{Ident, Span};

/// A surface type expr resolved for ONE emission site — analyze's decision
/// for how it spells here (the coordinate/Self-mention rewrites per
/// position; emit only prints).
#[derive(Debug, Clone)]
pub enum SiteExpr {
    /// A plain path, optionally applied — `String`, `dtt::L0`, `Self`,
    /// `Nat::Succ<..>` (args recursively resolved).
    Path {
        segments: Vec<Ident>,
        args: Vec<SiteExpr>,
        span: Span,
    },
    /// `Self::member` — the ATB-mention spelling (the AsTrait/Interface
    /// decls and the blanket's const/fn types; p10 law 7's form).
    SelfMention { member: Ident, span: Span },
    /// `<I as Interface>::member` — the inherent-forwarder spelling.
    InterfaceProj { member: Ident, span: Span },
    /// `<D as AsTrait>::member` — the mod-root projection spelling;
    /// `via_super` selects the elim hook's `<P as super::AsTrait>::member`.
    AsTraitProj { member: Ident, via_super: bool, span: Span },
    /// `<{of} as {path}>::{member}` — a qualified projection of an
    /// arbitrary expr through a trait path. Minted by the statement
    /// desugar (T7): the `A = B` sugar's T coordinate, `<A as
    /// dtt::InferType>::Type` — the rework's `TypeOf<A>` (the kernel has
    /// the `OfTerm` alias but not `TypeOf`, so the coordinate spells the
    /// expansion; dtt_design_rework §Universe Levels). T9's congr!
    /// lowering reuses the form (`<F<A> as InferType>::Type`,
    /// dtt_design §`Eq::congr!()`).
    TraitProj {
        of: Box<SiteExpr>,
        path: Vec<Ident>,
        member: Ident,
        span: Span,
    },
}

/// One argument of a resolved trait bound — positional or coord-named
/// (order preserved; `V = V` surface args stay named).
#[derive(Debug, Clone)]
pub enum SiteArg {
    Pos(SiteExpr),
    Named { name: Ident, expr: SiteExpr },
}

/// A trait bound resolved for one emission site: the `+`-chain as full
/// resolved paths (`crate::Entity`, `dtt::Univ` — analyze prefixes), the
/// args attaching to the chain's last entry (per the surface BNF). p10 law
/// 14: the surface `?Sized` relaxation is dropped (never carried into the
/// plan).
#[derive(Debug, Clone)]
pub struct SiteBound {
    pub chain: Vec<Vec<Ident>>,
    pub args: Vec<SiteArg>,
    pub span: Span,
}

/// One surface type expr resolved for every site it prints at.
#[derive(Debug)]
pub struct SiteExprs {
    /// The ATB-decl site (AsTrait/Interface members) and the blanket's
    /// const/fn types — `Self::` mentions.
    pub atb: SiteExpr,
    /// The inherent-forwarder site — `<I as Interface>::` projections.
    pub inherent: SiteExpr,
    /// The mod-root site (free fns) — `<D as AsTrait>::` projections.
    pub proj: SiteExpr,
}

/// A telescope coordinate — an `AsType` struct param AND a leading
/// `AsTrait`/`Interface` ATB. `param_bound` and `atb_bound` are the same
/// surface bound resolved for their two sites (params spell coordinates
/// plainly; ATB decls Self-mention them).
#[derive(Debug)]
pub struct Coord {
    pub name: Ident,
    pub span: Span,
    pub param_bound: SiteBound,
    pub atb_bound: SiteBound,
    /// The mod-root role-name alias (`pub type Entity<D> = <D as
    /// AsTrait>::E;` — p10:676, dtt_design §zstruct's public projection
    /// name for the coordinate), minted when the coordinate's name
    /// abbreviates its bound's principal trait (`E: Entity`); `None`
    /// otherwise (p10's `V: Sense` carries no dedicated alias).
    pub alias: Option<Ident>,
}

/// A record member — a trailing `AsTrait`/`Interface` ATB. The GAT carries
/// its argument bounds once (they print identically in the decls and the
/// blanket).
#[derive(Debug)]
pub enum Member {
    /// `type Field: Bound;`
    Field { name: Ident, bound: SiteBound, span: Span },
    /// `const C: T;` — forwarded in the blanket (`ty.atb`) and an inherent
    /// forwarder (`ty.inherent`); no mod-root item (consts are value-level).
    Const { name: Ident, ty: SiteExprs, span: Span },
    /// `fn f(..) -> ..;` — declared in the traits, forwarded in the blanket
    /// (`atb`), inherent forwarders (`inherent`), and the mod-root free fn
    /// (`proj`).
    Fn {
        name: Ident,
        params: Vec<FnParam>,
        ret: SiteExprs,
        span: Span,
    },
    /// `type G<Args>: Bound;` — the method-as-GAT.
    Gat { name: Ident, args: Vec<GatArg>, bound: SiteBound, span: Span },
}

/// A surface fn parameter, its type resolved per site.
#[derive(Debug)]
pub struct FnParam {
    pub name: Ident,
    pub ty: SiteExprs,
    pub span: Span,
}

/// A GAT argument with its bound (`X: XTrait`).
#[derive(Debug)]
pub struct GatArg {
    pub name: Ident,
    pub bound: SiteBound,
    pub span: Span,
}

/// The declared universe level, resolved for its three emission sites (the
/// p10 spellings: a constant prints `dtt::Lx` everywhere; a parameter names
/// a `Universe` coordinate and projects it per site).
#[derive(Debug)]
pub struct LevelPlan {
    /// The `impl dtt::Type<{..}> for AsType<..>` head and `InferUniv`'s
    /// value — the plain coordinate (or the constant).
    pub as_type: SiteExpr,
    /// Data's `InferType` blanket: `type Univ = {..}` —
    /// `<I as Interface>::U` (or the constant).
    pub data_univ: SiteExpr,
    /// The elim hook: `InU = {..}` — `<P as super::AsTrait>::U` (or the
    /// constant).
    pub elim_inu: SiteExpr,
}

/// The entire zstruct emission as data — the module tree's names, every
/// bound, every ATB, every alias (analyze fills it; emit stamps it).
#[derive(Debug)]
pub struct ZstructPlan {
    pub name: Ident,
    pub span: Span,
    pub coords: Vec<Coord>,
    pub members: Vec<Member>,
    pub level: LevelPlan,
}
