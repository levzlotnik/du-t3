//! The zfn plan — the subscription IR (T6). Every decision is made here as
//! data: `analyze/match.rs` (the match lowering — captures, IH detection +
//! classification, the RHS re-spelling, every recursion clause incl. the
//! p16 cascade bound) resolves the surface into these types and `emit/zfn.rs`
//! only prints (full_project §`dtt-macros`). The shape is probe-16's Concat
//! subscription (the witness-in-record design, spelling 2): the body-minted
//! `M`, the `InputRec` record + `Domain` impl, ctor-keyed `Arm__{Ctor}`
//! handlers (the kernel hook + the domain hook + the decl-family impl with
//! the RHS), ctor-keyed TMD impls mirroring the motive GAT values (with the
//! **cascade bound**), the `Capture`/`CapMotive` exhaustiveness witness, and
//! `Body`/`Fn`/`Apply` — §8a's wall is dead (FINDINGS §7e/§8a).

use proc_macro2::{Ident, Span};

use super::decl_zfn::PiCoord;
use super::zstruct::SiteBound;

/// One ctor-pattern binding of an arm (`Head: TypeCheck<T>`,
/// `Tail: List::AsTrait<U = U, T = T>`).
#[derive(Debug)]
pub struct ZfnBinding {
    pub name: Ident,
    /// The binding's surface span (the minting span of its GAT entries —
    /// the driver-era ledger).
    #[allow(dead_code)]
    pub span: Span,
    /// The bound at every generic/GAT-param site it prints at (the arm
    /// struct's hook/family/TMD generics, the scrutinee motive's GAT
    /// params) — the zfn slice's plain spelling (the module imports the
    /// domains; kernel names are `dtt::`-qualified).
    pub bound: SiteBound,
    /// The binding is a RECURSIVE occurrence of the scrutinee's domain
    /// (`Tail: List::AsTrait<..>` inside a match over `List`) — it mints an
    /// `IH_{name}` GAT param on the scrutinee motive (dtt_design law 5) and
    /// is carried by the recursion clauses.
    pub recursive: bool,
}

/// The arm RHS, fully resolved — a path tree whose recursive-call sites are
/// `Ih` leaves (the double projection over `InputRec<{call args}>`).
#[derive(Debug, Clone)]
pub enum ZfnRhs {
    /// A path, optionally applied — `L2`, `List::Cons<U, T, Head, {..}>`
    /// (segments verbatim: the emission imports the domains the analysis
    /// collected; args recursively resolved).
    Path {
        segments: Vec<Ident>,
        args: Vec<ZfnRhs>,
        span: Span,
    },
    /// A recursive call's fiber — lowered in full at emit:
    /// `<<InputRec<{args}> as {decl}::TypeMotiveDomain<{coords}, M>>::TypeInd
    ///     as {decl}::TypeFamily<{coords}, InputRec<{args}>>>::Out`.
    Ih(Box<ZfnIh>),
}

impl ZfnRhs {
    /// The node's surface span (the minting span of the piece).
    pub fn span(&self) -> Span {
        match self {
            ZfnRhs::Path { span, .. } => *span,
            ZfnRhs::Ih(ih) => ih.span,
        }
    }

    /// The canonical structural key — the recursion clauses' dedup identity
    /// (two calls with identical coordinates share one clause; a
    /// direct-form call's coordinates ARE the per-binding absorber shape).
    pub fn key(&self) -> String {
        match self {
            ZfnRhs::Path { segments, args, .. } => {
                let path = segments
                    .iter()
                    .map(|s| s.to_string())
                    .collect::<Vec<_>>()
                    .join("::");
                if args.is_empty() {
                    path
                } else {
                    format!(
                        "{path}<{}>",
                        args.iter().map(|a| a.key()).collect::<Vec<_>>().join(", ")
                    )
                }
            }
            ZfnRhs::Ih(ih) => format!(
                "Ih<{}>",
                ih.args.iter().map(|a| a.key()).collect::<Vec<_>>().join(", ")
            ),
        }
    }

    /// The bare in-scope name this node spells, if it is one (`L2`, `U`).
    pub fn plain_ident(&self) -> Option<&Ident> {
        match self {
            ZfnRhs::Path { segments, args, .. } if segments.len() == 1 && args.is_empty() => {
                Some(&segments[0])
            }
            _ => None,
        }
    }
}

/// One recursive call — `{OwnName}::Apply<{args}>` in the arm RHS, with its
/// record args resolved (one per telescope field, in field order).
#[derive(Debug, Clone)]
pub struct ZfnIh {
    /// The call's record args — the `InputRec<{args}>` application (the
    /// clause's and the fiber's coordinates).
    pub args: Vec<ZfnRhs>,
    /// DIRECT-FORM (the call args are exactly bindings + captures — bare
    /// in-scope idents): the per-binding absorber clause's own coordinates
    /// cover the fiber, and the scrutinee motive's `IH_{binding}` GAT
    /// param (law 5) is its mirror. MODIFIED-ARGS (any arg synthesized):
    /// the per-call-site clause, keyed by these actual coordinates.
    ///
    /// The classification is the driver-era ledger (the emitted shape is
    /// uniform — the clause set decides); the unit tests read it.
    #[allow(dead_code)]
    pub direct_form: bool,
    pub span: Span,
}

/// One recursion clause — the absorber — assumed at an arm's decl-family impl
/// (and, by the p16 cascade, the arm's ctor-keyed TMD impl):
/// `where InputRec<{args}>: {decl}::TypeMotiveDomain<{coords}, M>`.
#[derive(Debug)]
pub struct ZfnClause {
    /// The clause's `InputRec` application args (the call's coordinates).
    pub args: Vec<ZfnRhs>,
    /// The canonical key (the dedup identity — one `ZfnRhs::key` per arg).
    pub key: String,
    pub span: Span,
}

/// One match arm — the ctor-keyed family member + its TMD mirror data.
#[derive(Debug)]
pub struct ZfnArm {
    /// The ctor name (the arm's key: the handler struct, the motive GAT,
    /// the family/TMD impl points).
    pub ctor: Ident,
    pub span: Span,
    /// The ctor pattern's fresh bindings, in pattern order.
    pub bindings: Vec<ZfnBinding>,
    /// The arm's `type Out` value (the RHS, resolved).
    pub rhs: ZfnRhs,
    /// The recursion clauses (deduped per call site — the direct-form
    /// calls share the per-binding shape; modified-args calls key their
    /// own). Assumed at the decl-family impl AND the TMD impl (the cascade).
    pub clauses: Vec<ZfnClause>,
}

/// The match's scrutinee — the elimination point.
#[derive(Debug)]
pub struct ZfnScrutinee {
    /// The matched telescope FIELD (`L1` — bound by the match, never a
    /// capture). The driver-era ledger (the emission derives the capture
    /// set from the fields' `scrutinee` flags).
    #[allow(dead_code)]
    pub field: Ident,
    /// The scrutinee's DOMAIN (`List` — the elim/motive machinery's owner).
    pub domain: Ident,
    /// The scrutinee's coord VALUES, in AsTrait order (`U`, `T` — the
    /// motive head args; the fiber value's args). The FIRST is the
    /// scrutinee's LEVEL (the domain AsTrait's leading coord — the `U`;
    /// the arms' kernel hooks carry it as their `InU`/`OutU`).
    pub coord_values: Vec<ZfnRhs>,
    pub span: Span,
}

/// One term arg of the restated telescope, re-spelled for the zfn sites
/// (the emission imports the domains, so membership bounds print 2-segment
/// `{Domain}::AsTrait<..>` — p16:362's style, vs the decl module's
/// `crate::`-rooted 3-segment).
#[derive(Debug)]
pub struct ZfnField {
    pub name: Ident,
    /// The field's surface span (the minting span of its Domain-impl entry
    /// — the driver-era ledger).
    #[allow(dead_code)]
    pub span: Span,
    /// The field's bound at the zfn sites (the `Domain` impl generics, the
    /// capture slots of every arm impl).
    pub bound: SiteBound,
    /// The field is the match's scrutinee (bound by the match — never a
    /// capture).
    pub scrutinee: bool,
}

/// The entire zfn emission as data — probe-16's Concat module tree (the
/// body-minted motive key, the input record, the ctor-keyed arms with the
/// domain hooks + the decl-family impls + the TMD mirrors, the capture
/// motive, the subscription), filled by `analyze`, stamped by `emit`.
#[derive(Debug)]
pub struct ZfnPlan {
    /// The zfn's name — the emitted module AND the self-name of its own
    /// `Apply` (the recursive-call detection key).
    pub name: Ident,
    /// `{DeclPath}` — the subscribed decl (a name → path).
    pub decl: Ident,
    pub span: Span,
    /// The restated coordinate telescope (`U: Universe`, `T: Type<U>`) —
    /// the decl slice's `PiCoord` (the plain param bounds).
    pub coords: Vec<PiCoord>,
    /// The restated term telescope (the `InputRec` record's fields),
    /// re-spelled for the zfn sites.
    pub fields: Vec<ZfnField>,
    /// The domains the emission imports (`use crate::{..}`), in emission
    /// order: the scrutinee's domain, the decl, then every other domain a
    /// binding or the RHS mentions (deduped).
    pub imports: Vec<Ident>,
    pub scrutinee: ZfnScrutinee,
    pub arms: Vec<ZfnArm>,
}

impl ZfnPlan {
    /// The capture names, in telescope order (the `Capture` shape): every
    /// telescope name except the scrutinee — the FIXED coords plus the
    /// non-matched term args (p16:440: L1 is bound by the match, so it
    /// does NOT appear in the capture).
    pub fn captures(&self) -> Vec<Ident> {
        self.coords
            .iter()
            .map(|c| c.name.clone())
            .chain(
                self.fields
                    .iter()
                    .filter(|f| !f.scrutinee)
                    .map(|f| f.name.clone()),
            )
            .collect()
    }

    /// The in-scope telescope names at an arm RHS (the scrutinee excluded).
    #[allow(dead_code)] // the driver-era ledger (analyze holds the live copy)
    pub fn telescope_scope(&self) -> Vec<String> {
        self.coords
            .iter()
            .map(|c| c.name.to_string())
            .chain(
                self.fields
                    .iter()
                    .filter(|f| !f.scrutinee)
                    .map(|f| f.name.to_string()),
            )
            .collect()
    }
}