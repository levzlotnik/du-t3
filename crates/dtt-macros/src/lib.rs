//! `dtt-macros` — the `dtt!` proc-macro crate (all macros, one crate).
//!
//! A compiler in three phases — `TokenStream ──parse──▶ syntax ──analyze──▶
//! plan ──emit──▶ TokenStream` — plus `convention.rs` (the ABI: every fixed
//! name and module-shape constant) and `diagnostics.rs`. THIN `lib.rs`: no
//! other exports (proc-macro crates cannot export ordinary items).
//!
//! **T2 state: phase-1 only — parse.** No analysis, no emission: a parsed
//! node yields a spanned `compile_error!("not yet emitted: <kind>")` (one per
//! node, the constant tag per node kind); an **empty** `dtt! {}` expands to
//! nothing; parse errors yield spanned diagnostics.

mod analyze;
mod convention;
mod diagnostics;
mod emit;
mod parse;
mod plan;
mod syntax;

#[cfg(test)]
mod tests;

use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;

/// The single entry point. All node kinds are productions inside it:
/// `dtt_block ::= "{" (zenum | zstruct | decl zfn | zfn | theorem | proof)* "}"`.
///
/// An empty block expands to nothing:
///
/// ```
/// dtt_macros::dtt! {}
/// ```
///
/// Every node kind currently parses and then reports itself as not yet
/// emitted — one spanned `compile_error!` per node, carrying the node's
/// surface span:
///
/// ```compile_fail
/// dtt_macros::dtt! {
///     zenum List<U: Universe, T: Type<U>>: Type<U> {
///         Nil<U, T>,
///         Cons<U, T, Head: TypeCheck<T>, Tail: List::AsTrait<U = U, T = T>>,
///     }
///     zstruct Schema: Type<L1> {
///         type Entity: Entity + ?Sized;
///         const GENERATOR: Self::Generator;
///         fn describe() -> String;
///     }
///     decl zfn ListBinOp<
///         U: Universe, T: Type<U>,
///         L1: List::AsTrait<U = U, T = T>,
///         L2: List::AsTrait<U = U, T = T>
///     >: List::AsTrait<U = U, T = T>;
///     zfn Concat<U: Universe, T: Type<U>,
///         L1: List::AsTrait<U = U, T = T>,
///         L2: List::AsTrait<U = U, T = T>
///     >: List::AsTrait<U = U, T = T> {
///         match L1 as List::AsTrait<U = U, T = T> {
///             List::Nil<U, T> => L2,
///             List::Cons<Head: TypeCheck<T>, Tail: List::AsTrait<U = U, T = T>> =>
///                 List::Cons<U, T, Head, Concat::Apply<Tail, L2>>,
///         }
///     }
///     theorem AppendNil<U: Universe, T: Type<U>, L: List::AsTrait<U = U, T = T>>:
///         Concat::Apply<U, T, L, List::Nil<U, T>> = L;
///     proof AppendNil {
///         Eq::Refl<U, T, Concat::Apply<U, T, L, List::Nil<U, T>>>
///     }
/// }
/// ```
///
/// Parse errors are spanned diagnostics pointing at the offending token:
///
/// ```compile_fail
/// dtt_macros::dtt! { zenum Bad<T: >: Type<L1> { Zero } }
/// ```
#[proc_macro]
pub fn dtt(input: TokenStream) -> TokenStream {
    expand(TokenStream2::from(input)).into()
}

/// The internal pipeline (unit-testable without rustc): parse → (for now)
/// the not-yet-emitted / error `compile_error!`s.
pub(crate) fn expand(input: TokenStream2) -> TokenStream2 {
    let mut cursor = parse::Cursor::new(input);
    match parse::parse_dtt_block(&mut cursor) {
        Ok(block) if block.nodes.is_empty() => TokenStream2::new(),
        Ok(block) => diagnostics::to_compile_errors(&not_yet_emitted(&block)),
        Err(err) => diagnostics::to_compile_errors(std::slice::from_ref(&err)),
    }
}

/// One `NotYetEmitted` error per node, spanned at the node — the constant tag
/// comes from `syntax::Node::kind()`.
fn not_yet_emitted(block: &syntax::DttBlock) -> Vec<diagnostics::Error> {
    block
        .nodes
        .iter()
        .map(|node| diagnostics::Error {
            inner: diagnostics::ErrorKind::NotYetEmitted(node.kind()),
            span: node.span(),
        })
        .collect()
}
