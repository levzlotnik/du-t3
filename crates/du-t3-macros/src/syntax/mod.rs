//! The surface AST for `program!`: `zenum`, `zstruct`, `decl zfn`, and `zfn`
//! (both standalone and `zfn as Sig`), module-attached `impl Dom { ... }`
//! blocks, together with expressions, matches, `let` compute blocks, and
//! struct literals.

use proc_macro2::{Ident, Span, TokenStream};

/// A top-level item inside a `program! { ... }` block.
#[derive(Clone)]
pub enum Item {
    /// An inductive domain: `zenum Name<T: Type> { Ctors }`.
    Zenum(Zenum),
    /// A record domain: `zstruct Name<T: Type> { items }`.
    Zstruct(Zstruct),
    /// A declared function signature: `decl zfn Name<Args>: Ret;`.
    DeclZfn(DeclZfn),
    /// A clause-function: `zfn [as Sig] Name<Args>: Ret { body }`.
    Zfn(Zfn),
    /// A module-attached block: `impl<Params...> Dom<Args...> { items }`,
    /// merged into the `zenum` / `zstruct` of the same name.
    Impl(ImplBlock),
}

/// A module-attached `impl Dom { ... }` block. Its items merge into the
/// `pub mod Dom` of the `zenum` or `zstruct` declared in the same
/// `program!` block, in declaration order.
#[derive(Clone)]
pub struct ImplBlock {
    /// Span of the `impl` keyword.
    pub span: Span,
    /// Impl-level parameters (`impl<T: Type, ...>`), prepended to the
    /// telescope of every associated `zfn`.
    pub params: Vec<Param>,
    /// The target domain name.
    pub target: Ident,
    /// Domain arguments written after the target (`impl Vec<T, N = K>` gives
    /// `[T, N = K]`); they instantiate the receiver bound of `Self`.
    pub target_args: Vec<TokenStream>,
    /// The block's items, in declaration order.
    pub items: Vec<ImplItem>,
}

/// One item inside an `impl Dom { ... }` block.
#[derive(Clone)]
pub enum ImplItem {
    /// A module-attached `[pub] macro_rules! name { ... }`.
    Macro(MacroDef),
    /// An associated clause-function (`zfn` / `zfn as Sig`).
    Zfn(Zfn),
    /// An ordinary Rust item, passed through verbatim into `pub mod Dom`.
    Rust(RustItem),
}

/// A `[pub] macro_rules! name { rules }` inside `impl Dom { ... }`.
#[derive(Clone)]
pub struct MacroDef {
    /// Leading attributes (doc comments included).
    pub attrs: TokenStream,
    /// Whether the macro is declared `pub` (re-exported from `Dom` and
    /// usable from other crates).
    pub is_pub: bool,
    /// The macro name.
    pub name: Ident,
    /// The rule body inside the braces, verbatim.
    pub body: TokenStream,
}

/// An ordinary Rust item inside `impl Dom { ... }`, emitted verbatim.
#[derive(Clone)]
pub struct RustItem {
    /// Leading attributes (doc comments included).
    pub attrs: TokenStream,
    /// The item tokens from its first keyword through its body or `;`.
    pub tokens: TokenStream,
}

/// An inductive domain: `zenum Name<Params...> [: <Indices...> -> Type] { Ctors }`.
#[derive(Clone)]
pub struct Zenum {
    /// The domain name.
    pub name: Ident,
    /// Uniform domain parameters (`<T: Type, ...>`).
    pub params: Vec<Param>,
    /// Varying ATB indices (`: <N: Nat::AsTrait, ...> -> Type`).
    pub indices: Vec<Param>,
    /// The constructors, in declaration order.
    pub ctors: Vec<Ctor>,
}

/// A record domain.
#[derive(Clone)]
pub struct Zstruct {
    /// The domain name.
    pub name: Ident,
    /// The domain type parameters.
    pub params: Vec<Param>,
    /// Explicit trailing `where` predicates, in declaration order.
    pub where_preds: Vec<TokenStream>,
    /// The record items, in declaration order.
    pub items: Vec<StructItem>,
}

/// One item of a `zstruct` declaration: a type field, a constant, or a
/// runtime function.
#[derive(Clone)]
pub enum StructItem {
    /// A type field: `type Name: Bound;`.
    Type {
        /// The field name.
        name: Ident,
        /// The field bound.
        bound: TokenStream,
    },
    /// A constant item: `const Name: Ty;`.
    Const {
        /// The constant name.
        name: Ident,
        /// The constant type.
        ty: TokenStream,
    },
    /// A runtime function item: `fn Name(sig);`.
    Fn {
        /// The function name.
        name: Ident,
        /// The function signature (parameter list and optional return type).
        sig: TokenStream,
    },
}

/// A declared function signature.
#[derive(Clone)]
pub struct DeclZfn {
    /// The signature name.
    pub name: Ident,
    /// The input telescope.
    pub args: Vec<Param>,
    /// The declared result bound.
    pub ret: TokenStream,
    /// Explicit trailing `where` predicates, in declaration order.
    pub where_preds: Vec<TokenStream>,
}

/// A clause-function: standalone or implementing a declared signature.
#[derive(Clone)]
pub struct Zfn {
    /// Leading attributes (doc comments included), placed on the module.
    pub attrs: TokenStream,
    /// The function name.
    pub name: Ident,
    /// The declared signature path when written `zfn as Sig`.
    pub sig: Option<Vec<Ident>>,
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

/// A named parameter with its bound (`Name: Bound`). An empty `bound` is an
/// unbounded parameter (`Name`).
#[derive(Clone)]
pub struct Param {
    /// The parameter name.
    pub name: Ident,
    /// The parameter bound (empty when omitted).
    pub bound: TokenStream,
}

/// A constructor of a `zenum`.
#[derive(Clone)]
pub struct Ctor {
    /// The constructor name.
    pub name: Ident,
    /// The constructor arguments, in declaration order.
    pub args: Vec<Arg>,
    /// Optional explicit result type after `=>`.
    pub ret: Option<TokenStream>,
}

/// A constructor or match-pattern argument: either `Name: Bounds` or a bare
/// type expression.
#[derive(Clone)]
pub enum Arg {
    /// A named argument with bounds.
    Typed {
        /// The argument name.
        name: Ident,
        /// The argument bounds.
        bound: TokenStream,
    },
    /// A bare argument without a bound.
    Bare {
        /// The raw type tokens.
        tokens: TokenStream,
    },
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
