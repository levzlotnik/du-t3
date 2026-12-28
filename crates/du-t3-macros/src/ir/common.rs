//! Shared IR primitives: module nesting, typed/unbounded parameter telescopes,
//! and the same-block `DomainIndexTable` carrying domain parameter, index, and
//! constructor metadata.

use proc_macro2::{Ident, TokenStream};

use crate::convention::names as abi;
use crate::syntax::LifetimeParam;

/// Where an emitted clause-function or helper module lives, determining how it
/// imports its ambient scope and forwards `__scope` / `__fn`.
#[derive(Clone)]
pub enum ScopeNesting {
    /// A top-level `zfn` inside the user's module.
    TopLevel,
    /// An associated `zfn` inside `impl Dom { ... }`.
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
/// same-block `zenum`, used to unify refined scrutinee indices.
#[derive(Clone)]
pub struct CtorIndexInfo {
    /// Constructor name.
    pub name: String,
    /// Declared non-coordinate field names, in order.
    pub fields: Vec<String>,
    /// Index expressions in `z.indices` order (`(index_name, expr)`).
    pub ret_indices: Vec<(String, TokenStream)>,
}

/// One same-block `zenum`'s parameter, index, and constructor metadata.
#[derive(Clone)]
pub struct DomainIndexInfo {
    /// Domain name.
    pub name: String,
    /// Uniform domain parameters (`<T: Type, ...>`).
    pub params: Vec<TypeParam>,
    /// Declared ATB indices (`: <N: TNat::Value, ...> -> Type`).
    pub indices: Vec<TypeParam>,
    /// Constructors of the domain.
    pub ctors: Vec<CtorIndexInfo>,
}

impl DomainIndexInfo {
    /// Look up one constructor by name.
    pub fn ctor(&self, name: &str) -> Option<&CtorIndexInfo> {
        self.ctors.iter().find(|c| c.name == name)
    }
}

/// Same-block `zenum` metadata and known computational `zfn` table (from
/// same-block declarations and `use ... is zfn` / `extern ... is zfn` items).
#[derive(Clone, Default)]
pub struct DomainIndexTable {
    /// `zenum` domains declared in the same `program!` block.
    pub domains: Vec<DomainIndexInfo>,
    /// Known `zfn` paths (unqualified names, `Dom::Fn`, and full imported paths).
    pub zfns: Vec<String>,
    /// Known same-block `zstruct` field projection paths (`Dom::Field`), which
    /// evaluate unconditionally via `Eval<Dom::Field<...>>`.
    pub projections: Vec<String>,
    /// Same-block `zstruct` domain names declared in the current `program!` block.
    pub zstructs: Vec<String>,
    /// External `zstruct` domain names and paths registered via
    /// `use ... is zstruct` / `extern ... is zstruct`, whose non-builtin
    /// `Dom::Field<...>` paths evaluate as field projections.
    pub external_zstructs: Vec<String>,
}

/// Whether `field` is a built-in domain item emitted by `emit_zstruct` rather
/// than a user-declared record field projection.
fn is_non_projection_zstruct_item(field: &str) -> bool {
    matches!(
        field,
        "Data"
            | abi::AS_TYPE
            | abi::VALUE
            | abi::TERM
            | abi::DOMAIN_EXPR
            | abi::ELIM
            | abi::INTRO
            | abi::INTERFACE
            | "Matcher"
            | "Motive"
            | "AsDynTrait"
            | "formation"
            | "intro"
            | "elim"
            | "conv"
    ) || field.ends_with(abi::CAN_CALL_SUFFIX)
        || field.ends_with(abi::LOCAL_EVAL_SUFFIX)
        || field.ends_with(abi::LAMBDA_SUFFIX)
}

impl DomainIndexTable {
    /// Look up a domain by its unqualified name.
    pub fn domain(&self, name: &str) -> Option<&DomainIndexInfo> {
        self.domains.iter().find(|d| d.name == name)
    }

    /// Register one known `zfn` key if not already present.
    pub fn register_zfn(&mut self, key: String) {
        if !self.zfns.contains(&key) {
            self.zfns.push(key);
        }
    }

    /// Register one known `zstruct` field projection key (`Dom::Field`).
    pub fn register_projection(&mut self, key: String) {
        if !self.projections.contains(&key) {
            self.projections.push(key);
        }
    }

    /// Register one same-block `zstruct` domain name.
    pub fn register_zstruct(&mut self, key: String) {
        if !self.zstructs.contains(&key) {
            self.zstructs.push(key);
        }
    }

    /// Register one imported `zstruct` domain key (`Dom` or qualified path).
    pub fn register_external_zstruct(&mut self, key: String) {
        if !self.external_zstructs.contains(&key) {
            self.external_zstructs.push(key);
        }
    }

    /// Whether `dom_segs` refers to a known `zstruct` domain (same-block or
    /// registered via `use ... is zstruct` / `extern ... is zstruct`).
    pub fn is_zstruct(&self, dom_segs: &[Ident]) -> bool {
        let Some(last) = dom_segs.last() else {
            return false;
        };
        let last_s = last.to_string();
        if dom_segs.len() == 1 && self.zstructs.contains(&last_s) {
            return true;
        }
        if self.external_zstructs.contains(&last_s) {
            return true;
        }
        let full = dom_segs
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("::");
        if self.external_zstructs.contains(&full) {
            return true;
        }
        if dom_segs.len() >= 2 {
            let tail2 = format!("{}::{last_s}", dom_segs[dom_segs.len() - 2]);
            if self.external_zstructs.contains(&tail2) {
                return true;
            }
        }
        false
    }

    /// Whether `segs` refers to a known `zstruct` field projection (`Dom::Field`),
    /// either from a same-block `zstruct` or a registered external `zstruct` domain.
    pub fn is_projection(&self, segs: &[Ident], current_dom: Option<&Ident>) -> bool {
        if segs.len() < 2 || self.is_zfn(segs, current_dom) {
            return false;
        }
        let field = segs[segs.len() - 1].to_string();
        let dom_seg = segs[segs.len() - 2].to_string();
        let tail2 = format!("{dom_seg}::{field}");
        if self.projections.contains(&tail2) {
            return true;
        }
        if is_non_projection_zstruct_item(&field) {
            return false;
        }
        let dom_segs = &segs[..segs.len() - 1];
        if self.external_zstructs.contains(&dom_seg) {
            return true;
        }
        let dom_full = dom_segs
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("::");
        if self.external_zstructs.contains(&dom_full) {
            return true;
        }
        if dom_segs.len() >= 2 {
            let dom_tail2 = format!("{}::{dom_seg}", dom_segs[dom_segs.len() - 2]);
            if self.external_zstructs.contains(&dom_tail2) {
                return true;
            }
        }
        false
    }

    /// Whether a path `segs` resolves to a known computational `zfn` (or an
    /// emitted `_block_k::Block` / `_match_k::Match` carrier).
    pub fn is_zfn(&self, segs: &[Ident], current_dom: Option<&Ident>) -> bool {
        let Some(last) = segs.last() else {
            return false;
        };
        let last_s = last.to_string();
        if segs.len() >= 2 {
            let prev_s = segs[segs.len() - 2].to_string();
            if (last_s == "Block" && prev_s.starts_with("_block_"))
                || (last_s == "Match" && prev_s.starts_with("_match_"))
                || (last_s == "App" && prev_s == "_pi_motive")
            {
                return true;
            }
        }
        let full = segs
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("::");
        if self.zfns.contains(&full) {
            return true;
        }
        if segs.len() >= 2 {
            let tail2 = format!("{}::{}", segs[segs.len() - 2], last_s);
            if self.zfns.contains(&tail2) {
                return true;
            }
        }
        if let Some(dom) = current_dom {
            if segs.len() == 1 || (segs.len() == 2 && segs[0] == "super") {
                let dom_key = format!("{dom}::{last_s}");
                if self.zfns.contains(&dom_key) {
                    return true;
                }
            }
        }
        false
    }
}
