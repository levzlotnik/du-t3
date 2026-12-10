//! Shared IR primitives: module nesting, typed/unbounded parameter telescopes,
//! and the optional same-block domain constructor-index table used for index
//! unification on refined scrutinees.

use proc_macro2::{Ident, TokenStream};

use crate::syntax::LifetimeParam;

/// Where an emitted clause-function or helper module lives, determining how it
/// imports its ambient scope and forwards `__scope` / `__fn`.
#[derive(Clone)]
pub enum ScopeNesting {
    /// A top-level `zfn` or `zfn as Sig` module inside the user's module.
    TopLevel,
    /// An associated `zfn` or `zfn as Sig` inside `impl Dom { ... }`.
    InDomain {
        /// The enclosing domain module name.
        dom: Ident,
    },
    /// A child `_match_k`, `_block_k`, or `_struct_k` module at any depth.
    Child,
}

/// One generic type parameter, optionally bounded.
#[derive(Clone)]
pub struct TypeParam {
    /// Parameter identifier.
    pub name: Ident,
    /// Optional trait bound (`None` when unbounded).
    pub bound: Option<TokenStream>,
}

/// A lifetime + type parameter telescope in declaration order.
#[derive(Clone)]
pub struct Telescope {
    /// Lifetime parameters (`'a`, `'a: 'b`), emitted before type parameters.
    pub lifetimes: Vec<LifetimeParam>,
    /// Type parameters, in declaration order.
    pub params: Vec<TypeParam>,
}

impl Telescope {
    /// Build a telescope from lifetimes and `(Ident, TokenStream)` pairs,
    /// treating empty bounds as `None`.
    pub fn from_pairs(lifetimes: Vec<LifetimeParam>, pairs: &[(Ident, TokenStream)]) -> Self {
        let params = pairs
            .iter()
            .map(|(n, b)| TypeParam {
                name: n.clone(),
                bound: (!b.is_empty()).then(|| b.clone()),
            })
            .collect();
        Self { lifetimes, params }
    }

    /// Project the type parameters back to `(Ident, TokenStream)` pairs for
    /// `analyze/` helpers.
    pub fn as_pairs(&self) -> Vec<(Ident, TokenStream)> {
        self.params
            .iter()
            .map(|p| (p.name.clone(), p.bound.clone().unwrap_or_default()))
            .collect()
    }
}

/// One constructor's declared field names and index expressions from a
/// same-block `zenum`, used to unify refined scrutinee indices (such as
/// `TVec::Tail`'s `Self<N = TNat::Succ<K>>`).
#[derive(Clone)]
pub struct CtorIndexInfo {
    /// Constructor name.
    pub name: String,
    /// Declared non-coordinate field names, in order.
    pub fields: Vec<String>,
    /// Index expressions in `z.indices` order (`(index_name, expr)`).
    pub ret_indices: Vec<(String, TokenStream)>,
}

/// One same-block `zenum`'s constructor-index table entry.
#[derive(Clone)]
pub struct DomainIndexInfo {
    /// Domain name.
    pub name: String,
    /// Constructors of the domain.
    pub ctors: Vec<CtorIndexInfo>,
}

impl DomainIndexInfo {
    /// Look up one constructor by name.
    pub fn ctor(&self, name: &str) -> Option<&CtorIndexInfo> {
        self.ctors.iter().find(|c| c.name == name)
    }
}

/// Same-block `zenum` constructor-index information. Cross-block and
/// cross-crate matches work without an entry here by relying on rustc's native
/// `<Ctor as Dom::HasElim<...>>::Idx` normalization.
#[derive(Clone, Default)]
pub struct DomainIndexTable {
    /// Indexed `zenum` domains declared in the same `program!` block.
    pub domains: Vec<DomainIndexInfo>,
}

impl DomainIndexTable {
    /// Look up a domain by its unqualified name.
    pub fn domain(&self, name: &str) -> Option<&DomainIndexInfo> {
        self.domains.iter().find(|d| d.name == name)
    }
}
