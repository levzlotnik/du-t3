//! Parameter and argument spines shared by every surface construct: the
//! `Name: Bound` telescope entry, the `Telescope` pair form the analyzers and
//! emitters pass around, and constructor / match-pattern arguments.

use proc_macro2::{Ident, TokenStream};

/// A named parameter with its bound (`Name: Bound`). An empty `bound` is an
/// unbounded parameter (`Name`).
#[derive(Clone)]
pub struct Param {
    /// The parameter name.
    pub name: Ident,
    /// The parameter bound (empty when omitted).
    pub bound: TokenStream,
}

impl Param {
    /// Project a parameter list into the `(name, bound)` telescope form.
    pub fn telescope(params: &[Param]) -> Telescope {
        params
            .iter()
            .map(|p| (p.name.clone(), p.bound.clone()))
            .collect()
    }
}

/// A `(name, bound)` telescope: one entry per generic or value parameter, in
/// declaration order.
pub type Telescope = Vec<(Ident, TokenStream)>;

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
