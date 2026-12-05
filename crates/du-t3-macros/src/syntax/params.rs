//! Parameter and argument spines shared by every surface construct: the
//! `Name: Bound` telescope entry, the `'a [: 'b]` lifetime parameter, the
//! `Telescope` pair form the analyzers and emitters pass around, and
//! constructor / match-pattern arguments.

use proc_macro2::{Ident, Punct, Spacing, TokenStream, TokenTree};

/// A lifetime parameter `'a` or `'a: 'b`. The `name` is the identifier after
/// the tick (`a`, `b`, `static`); `bound` carries a full `'b` token stream.
#[derive(Clone)]
pub struct LifetimeParam {
    /// The lifetime name, without its leading tick.
    pub name: Ident,
    /// The optional outlives bound (`'b`), including its tick.
    pub bound: Option<TokenStream>,
}

impl LifetimeParam {
    /// Render the parameter's application form `'a`.
    pub fn name_ts(&self) -> TokenStream {
        let mut ts = TokenStream::new();
        ts.extend([
            TokenTree::Punct(Punct::new('\'', Spacing::Joint)),
            TokenTree::Ident(self.name.clone()),
        ]);
        ts
    }

    /// Render the parameter's declaration form `'a` or `'a: 'b`.
    pub fn decl_ts(&self) -> TokenStream {
        let name = self.name_ts();
        match &self.bound {
            Some(b) => quote::quote! { #name: #b },
            None => name,
        }
    }

    /// Render the parameter for a `PhantomData` tuple: `&'a ()` (a lifetime
    /// is not a type and may never appear bare inside a tuple).
    pub fn phantom_ts(&self) -> TokenStream {
        let name = self.name_ts();
        quote::quote! { & #name () }
    }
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
