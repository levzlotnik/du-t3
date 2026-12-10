//! Clause-function syntax: `zfn` / `zfn as Sig` declarations and the body
//! forms they lower from — direct expressions, matches, composable `let`
//! compute blocks, and struct literals.

use proc_macro2::{Ident, Span, TokenStream};

use super::params::{Arg, LifetimeParam, Param};

/// A signature reference written `as Sig` or `as Sig<TArg0, ...>` on a
/// `zfn as Sig` implementation.
#[derive(Clone)]
pub struct SigRef {
    /// The declared signature path segments (e.g. `[NatOp]` or `[TFn]`).
    pub path: Vec<Ident>,
    /// Optional specialized signature type arguments (empty for polymorphic
    /// `zfn as ListBinOp`, non-empty for specialized `zfn as TFn<A, B>`).
    pub args: Vec<TokenStream>,
}

/// A clause-function: standalone or implementing a declared signature.
#[derive(Clone)]
pub struct Zfn {
    /// Leading attributes (doc comments included), placed on the module.
    pub attrs: TokenStream,
    /// The function name.
    pub name: Ident,
    /// Lifetime parameters (`'a`, `'a: 'b`), emitted before type parameters.
    pub lifetimes: Vec<LifetimeParam>,
    /// The declared signature reference when written `zfn as Sig[<Args...>]`.
    pub sig: Option<SigRef>,
    /// The input telescope: `(name, bound)` per argument, in order.
    pub args: Vec<Param>,
    /// The declared result bound.
    pub ret: TokenStream,
    /// Explicit trailing `where` predicates, in declaration order.
    pub where_preds: Vec<TokenStream>,
    /// Leading `use ...;` items inside the function body.
    pub uses: Vec<TokenStream>,
    /// The body form: a match, a let block, a struct literal, or a direct
    /// expression.
    pub body: Body,
}

/// A clause-function or match-arm body.
#[derive(Clone)]
pub enum Body {
    /// A direct type expression.
    Expr(TokenStream),
    /// A pattern match on an in-scope scrutinee.
    Match(Match),
    /// A braced `let` compute block: zero or more bindings followed by the
    /// result form (an expression, a `match`, a struct literal, or a nested
    /// `let` block).
    Lets(Vec<Let>, Box<Body>),
    /// A struct literal: `Dom::AsTrait<TArgs...> { items }`.
    StructLit(StructLit),
    /// An impossible match arm (`Ctor<...> => !`): emits the arm carrier and
    /// `Input` impl, with no `ImplCompute` and no `Domain` impl.
    Impossible(Span),
}

/// A match expression on a scrutinee expression.
#[derive(Clone)]
pub struct Match {
    /// Span of the `match` keyword.
    pub span: Span,
    /// The scrutinee expression (either a parameter identifier or an arbitrary
    /// type-level expression such as `Callee::Call<...>` or `<I as ...>::Field`).
    pub scrut: TokenStream,
    /// The scrutinee point-judgement type (`Domain::AsTrait<...>`), or `None`
    /// when the `as Domain::AsTrait<...>` annotation is omitted and the type
    /// is inferred from the scrutinee variable's ambient bound.
    pub ty: Option<TokenStream>,
    /// The match arms, in declaration order.
    pub arms: Vec<Arm>,
}

/// One arm of a `match`: `CtorPath<PatArgs> => Body`.
#[derive(Clone)]
pub struct Arm {
    /// Span of the constructor path at the start of the arm.
    pub span: Span,
    /// Span of the arm body's leading token.
    pub rhs_span: Span,
    /// The constructor path segments (e.g. `[Nil]` or `[Pair, Data]`).
    pub ctor: Vec<Ident>,
    /// The constructor pattern arguments.
    pub args: Vec<Arg>,
    /// The arm body.
    pub body: Body,
}

/// One `let` binding inside a compute block: `let Name: Bound = Rhs;`.
#[derive(Clone)]
pub struct Let {
    /// Span of the `let` keyword.
    pub span: Span,
    /// The let-bound identifier.
    pub name: Ident,
    /// The declared bound.
    pub bound: TokenStream,
    /// The right-hand side expression.
    pub rhs: TokenStream,
}

/// A struct literal value of a `zstruct` domain.
#[derive(Clone)]
pub struct StructLit {
    /// Span of the leading domain path identifier.
    pub span: Span,
    /// The record domain path (all segments preceding `::AsTrait`).
    pub dom: Vec<Ident>,
    /// The literal's type arguments, in order.
    pub targs: Vec<TokenStream>,
    /// The literal's items, in declaration order.
    pub items: Vec<LitItem>,
}

/// One item inside a struct literal.
#[derive(Clone)]
pub enum LitItem {
    /// A type field assignment: `type Name = Rhs;`.
    Type {
        /// The field name.
        name: Ident,
        /// The field value tokens.
        rhs: TokenStream,
    },
    /// A constant assignment: `const Name: Ty = Rhs;`.
    Const {
        /// The constant name.
        name: Ident,
        /// The constant type tokens.
        ty: TokenStream,
        /// The constant value tokens.
        rhs: TokenStream,
    },
    /// A runtime function definition: `fn Name(params) -> Ret { body }`.
    Fn {
        /// The function name.
        name: Ident,
        /// The function signature tokens.
        sig: TokenStream,
        /// The function body tokens.
        body: TokenStream,
    },
}
