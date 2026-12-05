//! Domain declarations: inductive `zenum`s, record `zstruct`s, and `decl zfn`
//! function signatures, together with the constructor and record-item shapes
//! they own.

use proc_macro2::{Ident, TokenStream};

use super::params::{Arg, LifetimeParam, Param};

/// An inductive domain: `zenum Name<Lifetimes..., Params...> [: <Indices...> -> Type] { Ctors }`.
#[derive(Clone)]
pub struct Zenum {
    /// The domain name.
    pub name: Ident,
    /// Lifetime parameters (`'a`, `'a: 'b`), emitted before type parameters.
    pub lifetimes: Vec<LifetimeParam>,
    /// Uniform domain parameters (`<T: Type, ...>`).
    pub params: Vec<Param>,
    /// Varying ATB indices (`: <N: Nat::AsTrait, ...> -> Type`).
    pub indices: Vec<Param>,
    /// The constructors, in declaration order.
    pub ctors: Vec<Ctor>,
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

/// A record domain.
#[derive(Clone)]
pub struct Zstruct {
    /// The domain name.
    pub name: Ident,
    /// Lifetime parameters (`'a`, `'a: 'b`), emitted before type parameters.
    pub lifetimes: Vec<LifetimeParam>,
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
    /// A runtime function item: `fn Name(sig);` or `fn Name(sig) { body }`.
    Fn {
        /// The function name.
        name: Ident,
        /// The function signature (parameter list and optional return type).
        sig: TokenStream,
        /// Optional default body `{ ... }` (a `;`-terminated item has none).
        default_body: Option<TokenStream>,
    },
}

/// A declared function signature.
#[derive(Clone)]
pub struct DeclZfn {
    /// The signature name.
    pub name: Ident,
    /// Lifetime parameters (`'a`, `'a: 'b`), emitted before type parameters.
    pub lifetimes: Vec<LifetimeParam>,
    /// The input telescope.
    pub args: Vec<Param>,
    /// The declared result bound.
    pub ret: TokenStream,
    /// Explicit trailing `where` predicates, in declaration order.
    pub where_preds: Vec<TokenStream>,
}
