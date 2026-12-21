//! Cascade IR for bare `pub struct Fn<...>` + hidden `__du_t3_compute_<Fn>`
//! clause-functions and child helper modules (`_match_k`, `_block_k`, `_struct_k`).

use proc_macro2::{Ident, Span, TokenStream};

use crate::analyze::Oblig;
use crate::ir::carrier::{BlockSpec, CarrierSpec};
use crate::ir::common::{ScopeNesting, Telescope};
use crate::ir::match_::{MatchCaptureSpec, MatchKind};
use crate::ir::pi_motive::PiMotiveSpec;

/// One ordered index assignment on a `Value` return specification.
#[derive(Clone)]
pub struct RetIndex {
    /// Index associated-type name (e.g. `N`, `Rows`, `Cols`).
    pub name: Ident,
    /// Bound index expression.
    pub value: TokenStream,
    /// Declared index bound (when known from same-block metadata or explicit annotation).
    pub bound: Option<TokenStream>,
    /// Whether this index compares with `IsDefEq` (`true`) or exact `=` (`false`).
    pub uses_def_eq: bool,
}

/// Parsed `Dom::Value<...>` return specification.
#[derive(Clone)]
pub struct ValueRetInfo {
    /// Domain path segments without `Value`.
    pub dom_segs: Vec<Ident>,
    /// Domain path without `Value`.
    pub dom_path: TokenStream,
    /// Positional domain arguments (lifetimes and uniform type/value params).
    pub positional: Vec<TokenStream>,
    /// Ordered index assignments.
    pub indices: Vec<RetIndex>,
    /// `AsType` arguments (positional followed by index values).
    pub as_type_args: Vec<TokenStream>,
    /// Whether the domain is index-carrying.
    pub is_indexed: bool,
}

/// Classification of a `zfn` or match-arm return bound.
#[derive(Clone)]
pub enum RetKind {
    /// `Dom::Value<...>`.
    Value(ValueRetInfo),
    /// `TypeCheck<T>`.
    TypeCheck(TokenStream),
    /// Bare `Type`: a type-returning function.
    Type,
    /// Any other unsupported return bound (diagnosed at emit time).
    Other,
}

/// Complete return specification for a `zfn` or `_match_k`.
#[derive(Clone)]
pub struct RetSpec {
    /// Parsed return kind.
    pub kind: RetKind,
    /// Whether the raw return bound was literally bare `HasEval` (used by
    /// `du-t3-driver`'s synthetic `eval` surface-block probe `zfn`).
    pub is_has_eval: bool,
}

/// The lowered body of a standalone `zfn`.
pub enum CascadeBody {
    /// Direct expression (including lowered `_block_k`, `_struct_k`, or nested `_match_k`).
    Direct {
        /// Span of the body expression.
        span: Span,
        /// The lowered result expression.
        expr: TokenStream,
        /// Bubbled `{Fn}__CanCall` supertrait predicates (from inline struct literals, etc.).
        cancalls: Vec<TokenStream>,
        /// Body-internal non-`Self` obligations.
        obligs: Vec<Oblig>,
    },
    /// Top-level parameter `match` delegating through `_match_0`.
    Match {
        /// Span of the `match` keyword.
        span: Span,
        /// Scrutinee expression (`N`, `__Self`, etc.).
        scrut_expr: TokenStream,
        /// Domain path (`TNat`, `TList`, `Tree`, ...).
        dom_path: TokenStream,
        /// Eliminator trait path `Dom::Elim<Params...>`.
        dom_elim: TokenStream,
        /// Positional domain arguments (`Params...`).
        dom_params: Vec<TokenStream>,
        /// Index names of the scrutinee domain (empty for non-indexed domains).
        scrut_indices: Vec<Ident>,
        /// Capture arguments passed to `_match_0::Matcher<...>` or `_match_0::StepImpl<...>`.
        matcher_args: Vec<TokenStream>,
        /// Elimination strategy (`Small`, `SmallBelow`, `Large`, or `LargeBelow`).
        kind: MatchKind,
        /// Scrutinee evaluation + recursive self-call obligations.
        obligs: Vec<Oblig>,
        /// The nested `_match_0` capture module.
        match_mod: Box<MatchCaptureSpec>,
    },
    /// Top-level parameter `match` with changing extra arguments lowered via a
    /// synthesized Pi-valued motive (`_pi_motive` + `_match_0`, zero self-calls).
    PiMatch {
        /// Span of the `match` keyword.
        span: Span,
        /// Lowered Pi-motive match specification.
        pi_mod: Box<PiMotiveSpec>,
    },
}

/// Any helper submodule nested inside a `zfn`, `_match_k`, `_block_k`, or `_struct_k`.
pub enum ChildMod {
    /// A `_match_k` capture module.
    Match(Box<MatchCaptureSpec>),
    /// A `_block_k` grouped `let`-telescope module.
    Block(Box<BlockSpec>),
    /// A `_struct_k` struct-literal carrier module.
    Carrier(Box<CarrierSpec>),
}

/// One named typed hole `?name` discovered anywhere inside a `zfn`.
pub struct HoleSpec {
    /// Hole identifier (`name` from `?name`).
    pub name: Ident,
    /// Exact source span of `?name` (stamped onto `pub struct Hole`).
    pub span: Span,
    /// Captured ambient lifetimes and variables in scope at the hole site.
    pub captures: Telescope,
    /// Enclosing `Dtt::Expr` carrier type relative to `holes::<name>`.
    pub enclosing: TokenStream,
}

/// Complete IR of one standalone or associated `zfn`.
pub struct CascadeSpec {
    /// Leading surface attributes (doc comments included).
    pub attrs: TokenStream,
    /// Function struct name (`pub struct Name<...>`).
    pub name: Ident,
    /// Function span.
    pub span: Span,
    /// Module nesting (top-level vs inside `impl Dom`).
    pub nesting: ScopeNesting,
    /// Leading `use ...;` items.
    pub uses: Vec<TokenStream>,
    /// Input telescope (with raw surface bounds).
    pub telescope: Telescope,
    /// Explicit user `where` predicates (validated as `Subject: Bound`).
    pub where_preds: Vec<TokenStream>,
    /// Return specification.
    pub ret: RetSpec,
    /// Whether the top-level body is a `let` compute block.
    pub is_block_body: bool,
    /// Computation body (`Direct` or `Match`).
    pub body: CascadeBody,
    /// Sibling child modules (`_block_k`, `_struct_k`, nested `_match_k`).
    pub child_mods: Vec<ChildMod>,
    /// Named typed holes (`?name`) declared anywhere inside this `zfn`.
    pub holes: Vec<HoleSpec>,
}
