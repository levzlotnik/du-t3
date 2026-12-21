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
    /// Varying ATB indices (`: <N: Nat::Value, ...> -> Type`).
    pub indices: Vec<Param>,
    /// The constructors, in declaration order.
    pub ctors: Vec<Ctor>,
}

/// A runtime named field on a stateful `zenum` constructor: `name: Ty`.
#[derive(Clone)]
pub struct CtorField {
    /// The field name (emitted as `pub`).
    pub name: Ident,
    /// The field type.
    pub ty: TokenStream,
}

/// A constructor of a `zenum`.
#[derive(Clone)]
pub struct Ctor {
    /// The constructor name.
    pub name: Ident,
    /// The constructor arguments, in declaration order.
    pub args: Vec<Arg>,
    /// Optional runtime named fields (`{ x: X, ... }`); empty for ZST constructors.
    pub runtime_fields: Vec<CtorField>,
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

/// One item of a `zstruct` declaration: a type field (optionally generic /
/// unbounded / with `where` or default), a constant, or a runtime function.
#[derive(Clone)]
pub enum StructItem {
    /// A type field or GAT:
    /// `type Name [<Generics...>] [: Bound] [where Preds...] [= Default];`.
    Type {
        /// The field name.
        name: Ident,
        /// Optional generic parameter list `<...>` (including outer `< >`).
        generics: TokenStream,
        /// Forwarding generic argument names (`'a, X, Y`) extracted from `generics`.
        generic_args: Vec<TokenStream>,
        /// Optional field bound after `:` (empty when omitted).
        bound: TokenStream,
        /// Optional trailing `where ...` clause (including `where` keyword).
        where_clause: TokenStream,
        /// Optional default type after `=` (empty when omitted).
        default_ty: TokenStream,
    },
    /// A constant item: `const Name: Ty [= Default];`.
    Const {
        /// The constant name.
        name: Ident,
        /// The constant type.
        ty: TokenStream,
        /// Optional default constant expression after `=`.
        default_val: Option<TokenStream>,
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

/// A Pi function signature:
/// `decl zfn Name { ['a...,] TArgs... } [: <Indices...>] <IArgs...> -> Ret [where Preds...];`
#[derive(Clone)]
pub struct DeclZfn {
    /// Leading attributes (doc comments included).
    pub attrs: TokenStream,
    /// The signature name.
    pub name: Ident,
    /// Lifetime parameters inside `{ ... }`.
    pub lifetimes: Vec<LifetimeParam>,
    /// Uniform type/domain parameters inside `{ ... }` (`TArgs`).
    pub targs: Vec<Param>,
    /// Optional value-level indices after `: <...>` (mirroring `zenum`).
    pub indices: Vec<Param>,
    /// Applied argument telescope `<IArgs...>`.
    pub iargs: Vec<Param>,
    /// Declared result bound after `->`.
    pub ret: TokenStream,
    /// Optional trailing `where` predicates.
    pub where_preds: Vec<TokenStream>,
}
