//! The golden structural tests (T3 + T4 acceptance): the emission for a
//! surface vs the hand-validated probe module — **item-set equality, not
//! byte equality**: modules, traits (with their ATBs), structs, impl
//! heads, and aliases, in the same nesting. Spans and path prefixes
//! differ by construction (the probe was a single file: its
//! `crate::univ::Type` is the emission's `dtt::Type`; the emitted module
//! also carries the span/allow plumbing the probe took from file-level
//! attributes), so the walker compares *normalized inventories* — every
//! item name and every impl/trait head string, with the kernel path
//! prefix rewritten.
//!
//! T4's zenum goldens are `tmp/probe-07/pos.rs`'s List and Nat. The spec
//! also mandates the elim/conv motive machinery, which probe-07's
//! domain trees lack entirely — those additions are PINNED by the test's
//! mask (`mask_zenum_t4_additions`: the conv module; the Prop mirror,
//! the motives, the Ind terms and their kernel hooks inside elim; the
//! p16 total-space fiber ATB on the TypeFamily hook; and the documented
//! AsTrait judgement supertrait absent from the old probe). Everything
//! else — every module, trait, struct, impl head, and ATB, in nesting
//! order — must match the golden exactly; any shape drift outside the
//! pinned deviations fails the comparison.

use std::str::FromStr;

use proc_macro2::{Delimiter, TokenStream, TokenTree};

/// The Schema surface — the design docs' worked example at the probe's
/// trait spellings. This is `crates/dtt-corpus/src/lib.rs`'s `dtt!` block
/// (the use case); keep the two in lockstep.
const SCHEMA_SURFACE: &str = r#"
    zstruct Schema<E: Entity + ?Sized, V: Sense>: Type<L0> {
        type Container: Container<V>;
        type Generator: Generator<E, V, Self::Container>;
        const GENERATOR: Self::Generator;
        fn describe() -> String;
        type MethodAsGAT<X: XTrait>: RetType<Self::V>;
    }"#;

// ── the inventory ──

/// One walked item — the normalized inventory entry.
#[derive(Debug, Clone, PartialEq)]
enum Item {
    /// `mod Name { .. }` / `pub mod Name { .. }`.
    Mod { name: String, items: Vec<Item> },
    /// `trait Name [<params>] [: supers] { ATBs }` — `head` is the
    /// normalized params+supertraits string.
    Trait { name: String, head: String, items: Vec<Item> },
    /// `struct Name [<params>] (..);`.
    Struct { name: String, generics: String },
    /// `impl [<generics>] Trait for Self { .. }` — `head` is the
    /// normalized generics+trait+for-self string.
    Impl { head: String, items: Vec<Item> },
    /// A `type` item — an ATB inside a trait/impl body, a projection alias
    /// at module scope. `gat` marks a `<..>` argument list after the name.
    TypeDecl { name: String, gat: bool },
    /// A `fn` item (name only — bodies and signatures are not inventory).
    Fn { name: String },
    /// A `const` item (name only).
    Const { name: String },
}

/// Render an inventory to a comparable, diffable listing.
fn render(items: &[Item], depth: usize, out: &mut String) {
    for item in items {
        let pad = "  ".repeat(depth);
        match item {
            Item::Mod { name, items } => {
                out.push_str(&format!("{pad}mod {name}\n"));
                render(items, depth + 1, out);
            }
            Item::Trait { name, head, items } => {
                out.push_str(&format!("{pad}trait {name} [{head}]\n"));
                render(items, depth + 1, out);
            }
            Item::Struct { name, generics } => {
                out.push_str(&format!("{pad}struct {name} [{generics}]\n"));
            }
            Item::Impl { head, items } => {
                out.push_str(&format!("{pad}impl [{head}]\n"));
                render(items, depth + 1, out);
            }
            Item::TypeDecl { name, gat } => {
                out.push_str(&format!("{pad}type {name}{}\n", if *gat { "<..>" } else { "" }));
            }
            Item::Fn { name } => out.push_str(&format!("{pad}fn {name}\n")),
            Item::Const { name } => out.push_str(&format!("{pad}const {name}\n")),
        }
    }
}

/// The single normalization: the probe was one file — its kernel paths are
/// `crate::univ::..`, the emission routes them through the foundation
/// crate (`dtt::..`).
fn normalize(s: String) -> String {
    s.replace("crate::univ::", "dtt::")
}

/// The token string of a head slice — idents and puncts concatenated.
fn head_string(tokens: &[TokenTree]) -> String {
    let mut s = String::new();
    for tt in tokens {
        match tt {
            TokenTree::Ident(id) => s.push_str(&id.to_string()),
            TokenTree::Punct(p) => s.push(p.as_char()),
            TokenTree::Literal(l) => s.push_str(&l.to_string()),
            TokenTree::Group(_) => {}
        }
    }
    normalize(s)
}

/// Is this punct `>` the second half of an `->` (never a closing angle)?
fn closes_angle(tokens: &[TokenTree], i: usize) -> bool {
    match tokens.get(i) {
        Some(TokenTree::Punct(p)) if p.as_char() == '>' => !matches!(
            tokens.get(i.wrapping_sub(1)),
            Some(TokenTree::Punct(prev)) if prev.as_char() == '-'
        ),
        _ => false,
    }
}

/// Skip a balanced `<..>` starting at `i` (a `<`); returns the index after
/// its `>`. Groups inside are skipped wholesale; `->` never closes.
fn skip_angles(tokens: &[TokenTree], i: usize) -> usize {
    let mut depth = 0usize;
    let mut j = i;
    while j < tokens.len() {
        match &tokens[j] {
            TokenTree::Punct(p) if p.as_char() == '<' => depth += 1,
            TokenTree::Punct(p) if p.as_char() == '>' => {
                if closes_angle(tokens, j) {
                    depth -= 1;
                    if depth == 0 {
                        return j + 1;
                    }
                }
            }
            TokenTree::Group(_) => {}
            _ => {}
        }
        j += 1;
    }
    j
}

/// The item walker — the same production for both inventories.
fn walk(tokens: &[TokenTree]) -> Vec<Item> {
    let mut items = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        match &tokens[i] {
            // attributes: `#[..]` / `#![..]`
            TokenTree::Punct(p) if p.as_char() == '#' => {
                i += 1;
                if matches!(tokens.get(i), Some(TokenTree::Punct(p)) if p.as_char() == '!') {
                    i += 1;
                }
                if matches!(
                    tokens.get(i),
                    Some(TokenTree::Group(g)) if g.delimiter() == Delimiter::Bracket
                ) {
                    i += 1;
                }
            }
            TokenTree::Ident(id) if id.to_string() == "pub" => {
                i += 1;
                if matches!(
                    tokens.get(i),
                    Some(TokenTree::Group(g)) if g.delimiter() == Delimiter::Parenthesis
                ) {
                    i += 1;
                }
            }
            TokenTree::Ident(id) => match id.to_string().as_str() {
                "mod" => {
                    let name = ident_at(tokens, i + 1);
                    match tokens.get(i + 2) {
                        Some(TokenTree::Group(g)) if g.delimiter() == Delimiter::Brace => {
                            let inner: Vec<TokenTree> = g.stream().into_iter().collect();
                            items.push(Item::Mod { name, items: walk(&inner) });
                            i += 3;
                        }
                        _ => {
                            // `mod x;` — a declaration, no body.
                            items.push(Item::Mod { name, items: Vec::new() });
                            i += 3;
                        }
                    }
                }
                "trait" => {
                    let name = ident_at(tokens, i + 1);
                    let mut j = i + 2;
                    let mut head: Vec<TokenTree> = Vec::new();
                    if matches!(tokens.get(j), Some(TokenTree::Punct(p)) if p.as_char() == '<') {
                        let end = skip_angles(tokens, j);
                        head.extend_from_slice(&tokens[j..end]);
                        j = end;
                    }
                    // scan to the body brace, collecting the supertraits
                    loop {
                        match tokens.get(j) {
                            Some(TokenTree::Group(g)) if g.delimiter() == Delimiter::Brace => {
                                let inner: Vec<TokenTree> = g.stream().into_iter().collect();
                                items.push(Item::Trait {
                                    name,
                                    head: head_string(&head),
                                    items: walk(&inner),
                                });
                                i = j + 1;
                                break;
                            }
                            Some(TokenTree::Punct(p)) if p.as_char() == '<' => {
                                let end = skip_angles(tokens, j);
                                head.extend_from_slice(&tokens[j..end]);
                                j = end;
                            }
                            Some(tt) => {
                                head.push(tt.clone());
                                j += 1;
                            }
                            None => {
                                i = j;
                                break;
                            }
                        }
                    }
                }
                "struct" => {
                    let name = ident_at(tokens, i + 1);
                    let mut j = i + 2;
                    let mut generics: Vec<TokenTree> = Vec::new();
                    if matches!(tokens.get(j), Some(TokenTree::Punct(p)) if p.as_char() == '<') {
                        let end = skip_angles(tokens, j);
                        generics.extend_from_slice(&tokens[j..end]);
                        j = end;
                    }
                    // the tuple/brace body and the `;` are not inventory.
                    while let Some(tt) = tokens.get(j) {
                        match tt {
                            TokenTree::Punct(p) if p.as_char() == ';' => break,
                            _ => j += 1,
                        }
                    }
                    items.push(Item::Struct {
                        name,
                        generics: head_string(&generics),
                    });
                    i = j + 1;
                }
                "impl" => {
                    let mut j = i + 1;
                    let mut head: Vec<TokenTree> = Vec::new();
                    if matches!(tokens.get(j), Some(TokenTree::Punct(p)) if p.as_char() == '<') {
                        let end = skip_angles(tokens, j);
                        head.extend_from_slice(&tokens[j..end]);
                        j = end;
                    }
                    loop {
                        match tokens.get(j) {
                            Some(TokenTree::Group(g)) if g.delimiter() == Delimiter::Brace => {
                                let inner: Vec<TokenTree> = g.stream().into_iter().collect();
                                items.push(Item::Impl {
                                    head: head_string(&head),
                                    items: walk(&inner),
                                });
                                i = j + 1;
                                break;
                            }
                            Some(TokenTree::Ident(id)) if id.to_string() == "where" => {
                                // obligations are not inventory; scan to the body.
                                j += 1;
                                while let Some(tt) = tokens.get(j) {
                                    if let TokenTree::Group(g) = tt {
                                        if g.delimiter() == Delimiter::Brace {
                                            break;
                                        }
                                    }
                                    j += 1;
                                }
                            }
                            Some(tt) => {
                                head.push(tt.clone());
                                j += 1;
                            }
                            None => {
                                i = j;
                                break;
                            }
                        }
                    }
                }
                "use" => {
                    i = skip_to_semicolon(tokens, i + 1);
                }
                "type" => {
                    let name = ident_at(tokens, i + 1);
                    let gat =
                        matches!(tokens.get(i + 2), Some(TokenTree::Punct(p)) if p.as_char() == '<');
                    i = skip_to_semicolon(tokens, i + 1);
                    items.push(Item::TypeDecl { name, gat });
                }
                "fn" => {
                    let name = ident_at(tokens, i + 1);
                    i = skip_to_semicolon_or_brace(tokens, i + 1);
                    items.push(Item::Fn { name });
                }
                "const" | "static" => {
                    let name = match tokens.get(i + 1) {
                        Some(TokenTree::Ident(id)) => id.to_string(),
                        Some(TokenTree::Punct(p)) if p.as_char() == '_' => "_".to_string(),
                        _ => String::new(),
                    };
                    i = skip_to_semicolon_or_brace(tokens, i + 1);
                    items.push(Item::Const { name });
                }
                _ => {
                    i += 1; // stray tokens (`;`, separators) are not items
                }
            },
            _ => {
                i += 1;
            }
        }
    }
    items
}

fn ident_at(tokens: &[TokenTree], i: usize) -> String {
    match tokens.get(i) {
        Some(TokenTree::Ident(id)) => id.to_string(),
        _ => String::new(),
    }
}

/// Skip to the `;` past any groups (`use a::{..};`, `type X = ..;`).
fn skip_to_semicolon(tokens: &[TokenTree], mut i: usize) -> usize {
    while i < tokens.len() {
        match &tokens[i] {
            TokenTree::Punct(p) if p.as_char() == ';' => return i + 1,
            TokenTree::Group(_) => i += 1,
            _ => i += 1,
        }
    }
    i
}

/// Skip to the `;` (no-body item) or the first brace group (the body,
/// skipped wholesale — fn bodies are not inventory).
fn skip_to_semicolon_or_brace(tokens: &[TokenTree], mut i: usize) -> usize {
    while i < tokens.len() {
        match &tokens[i] {
            TokenTree::Punct(p) if p.as_char() == ';' => return i + 1,
            TokenTree::Group(g) if g.delimiter() == Delimiter::Brace => return i + 1,
            _ => i += 1,
        }
    }
    i
}

fn find_mod<'a>(items: &'a [Item], name: &str) -> Option<&'a [Item]> {
    items.iter().find_map(|it| match it {
        Item::Mod { name: n, items } if n == name => Some(items.as_slice()),
        _ => None,
    })
}

/// Expand ONE surface node through the pipeline (no rustc involvement —
/// the comparison is over the emitted tokens).
fn expanded_items(surface: &str) -> Vec<Item> {
    let stream = TokenStream::from_str(surface).expect("the fixture surface tokenizes");
    let block = {
        let mut cursor = crate::parse::Cursor::new(stream);
        crate::parse::parse_dtt_block(&mut cursor).expect("the fixture surface parses")
    };
    assert_eq!(block.nodes.len(), 1, "the fixture surface is one node");
    let node = &block.nodes[0];
    let plan = crate::analyze::plan_node(node).expect("the fixture surface analyzes");
    let tokens: Vec<TokenTree> = crate::emit::emit_node(&plan).into_iter().collect();
    walk(&tokens)
}

/// The T4 zenum surfaces — the corpus's `dtt!` block's List/Nat (see
/// `crates/dtt-corpus/src/lib.rs`); keep the two in lockstep.
const ZENUM_LIST_SURFACE: &str = r#"
    zenum List<U: Universe, T: Type<U>>: Type<U> {
        Nil<U, T>,
        Cons<U, T, Head: TypeCheck<T>, Tail: List::AsTrait<U = U, T = T>>,
    }"#;

const ZENUM_NAT_SURFACE: &str = r#"
    zenum Nat: Type<L1> {
        Zero,
        Succ<N: Nat::AsTrait>,
    }"#;

/// The pinned T4 additions — the elim/conv motive machinery the spec
/// mandates and probe-07's domain trees lack. Everything the mask keeps
/// must match the golden exactly; anything the emitter adds beyond BOTH
/// the golden and this mask fails the comparison.
///
/// - the `conv` module (the ctor-keyed routing layer — p13's fixed form);
/// - inside `elim`: the `{Type,Prop}Motive`/`PropFamily` traits, the
///   `{Type,Prop}Ind` terms, and the Inds' kernel hook impls (p13/p15/p16);
/// - the p16 total-space fiber ATB (`type Type: Type<Self::OutU>`) on the
///   `TypeFamily` hook — probe-07's hook is bare; p16 extended it;
/// - the design-mandated `AsTrait: TypeCheck<AsType<Self coords>>`
///   supertrait — probe-07 predates it, so exactly the two known heads are
///   normalized back to the golden's bare `Gate` head for this comparison.
fn mask_zenum_t4_additions(items: Vec<Item>) -> Vec<Item> {
    items
        .into_iter()
        .filter_map(|it| match it {
            Item::Mod { name, .. } if name == "conv" => None,
            Item::Mod { name, items } if name == "formation" => Some(Item::Mod {
                name,
                items: items
                    .into_iter()
                    .map(|it| match it {
                        Item::Trait { name, head, items } if name == "AsTrait" => {
                            let head = match head.as_str() {
                                ":Gate+TypeCheck<AsType>"
                                | ":Gate+TypeCheck<AsType<Self::U,Self::T>>" => {
                                    ":Gate".to_string()
                                }
                                other => panic!("unpinned zenum AsTrait head: {other}"),
                            };
                            Item::Trait { name, head, items }
                        }
                        other => other,
                    })
                    .collect(),
            }),
            Item::Mod { name, items } if name == "elim" => Some(Item::Mod {
                name,
                items: items
                    .into_iter()
                    .filter_map(|it| match it {
                        Item::Trait { name, .. }
                            if matches!(
                                name.as_str(),
                                "PropFamily" | "TypeMotive" | "PropMotive"
                            ) =>
                        {
                            None
                        }
                        Item::Struct { name, .. }
                            if matches!(name.as_str(), "TypeInd" | "PropInd") =>
                        {
                            None
                        }
                        Item::Impl { .. } => None,
                        Item::Trait { name, head, items } if name == "TypeFamily" => {
                            Some(Item::Trait {
                                name,
                                head,
                                items: items
                                    .into_iter()
                                    .filter(|it| {
                                        !matches!(it, Item::TypeDecl { name, .. } if name == "Type")
                                    })
                                    .collect(),
                            })
                        }
                        other => Some(other),
                    })
                    .collect(),
            }),
            other => Some(other),
        })
        .collect()
}

/// The probe-07 golden's domain subtree (List or Nat).
fn golden_zenum_items(domain: &str) -> Vec<Item> {
    let golden_src = include_str!("../../../tmp/probe-07/pos.rs");
    let stream = TokenStream::from_str(golden_src).expect("pos.rs tokenizes");
    let tokens: Vec<TokenTree> = stream.into_iter().collect();
    let root = walk(&tokens);
    find_mod(&root, domain)
        .unwrap_or_else(|| panic!("pos.rs declares pub mod {domain}"))
        .to_vec()
}

fn assert_inventory_eq(mine: Vec<Item>, golden: Vec<Item>, label: &str) {
    let mut mine_s = String::new();
    render(&mine, 0, &mut mine_s);
    let mut golden_s = String::new();
    render(&golden, 0, &mut golden_s);
    assert_eq!(
        mine_s, golden_s,
        "\n── emitted (mine) vs golden ({label}) inventories differ ──\n\
         mine:\n{mine_s}\ngolden:\n{golden_s}\n"
    );
}

/// **The zenum golden — List.** The emission for the List surface must
/// carry the same item inventory as probe-07's hand-validated List —
/// every module, trait (+ATBs), struct, and impl head, in the same
/// nesting — modulo the pinned T4 elim/conv additions and ONE pinned
/// rustc-forced substitution: the golden's domain-wide InferType blanket
/// vs the emission's per-ctor implants (the **T4 E0210 finding** — the
/// blanket `impl<L: AsTrait> dtt::InferType for L` is orphan-blocked in
/// the user crate post-split; it was legal in the single-file probes only
/// because `InferType` was local. The substitution is pinned on BOTH
/// sides below — anything else fails the comparison.)
#[test]
fn zenum_emission_matches_probe7_list_golden() {
    let root = expanded_items(ZENUM_LIST_SURFACE);
    let mine = find_mod(&root, "List")
        .expect("the emission expands to pub mod List")
        .to_vec();
    let mine = mask_zenum_t4_additions(mine);

    // the golden's blanket — dropped, and pinned (the walker's impl heads
    // omit the leading `impl` keyword):
    const GOLDEN_BLANKET: &str = "<L:AsTrait>dtt::InferTypeforL";
    // the emission's stand-ins — dropped, and pinned:
    const MINE_NIL: &str = "<U:Univ,T:Type<U>>dtt::InferTypeforNil<U,T>";
    const MINE_CONS: &str =
        "<U:Univ,T:Type<U>,Head:TypeCheck<T>,Tail:crate::List::AsTrait<U=U,T=T>>dtt::InferTypeforCons<U,T,Head,Tail>";

    let mine = drop_impl_by_head(mine, MINE_NIL, "the emission's Nil InferType implant");
    let mine = drop_impl_by_head(mine, MINE_CONS, "the emission's Cons InferType implant");
    let golden = drop_impl_by_head(
        golden_zenum_items("List"),
        GOLDEN_BLANKET,
        "the golden's domain blanket",
    );

    assert_inventory_eq(mine, golden, "probe-07 List");
}

/// Drop (and pin) ONE impl item by its normalized head — the head must
/// occur exactly once; the caller names what it expects in the message.
fn drop_impl_by_head(items: Vec<Item>, head: &str, what: &str) -> Vec<Item> {
    let mut found = 0;
    let mut seen: Vec<String> = Vec::new();
    let out: Vec<Item> = items
        .into_iter()
        .filter(|it| {
            if let Item::Impl { head: h, .. } = it {
                seen.push(h.clone());
                if h == head {
                    found += 1;
                    return false;
                }
            }
            true
        })
        .collect();
    assert_eq!(
        found, 1,
        "expected exactly one {what} (head `{head}`); the inventory's impl heads: {seen:#?}"
    );
    out
}

/// Drop (and pin) ONE type-alias item by name — the name must occur exactly
/// once; the caller names what it expects in the message. (The coord-alias
/// substitution's mechanism — same shape as `drop_impl_by_head`.)
fn drop_type_alias_by_name(items: Vec<Item>, name: &str, what: &str) -> Vec<Item> {
    let mut found = 0;
    let mut seen: Vec<String> = Vec::new();
    let out: Vec<Item> = items
        .into_iter()
        .filter(|it| {
            if let Item::TypeDecl { name: n, .. } = it {
                seen.push(n.clone());
                if n == name {
                    found += 1;
                    return false;
                }
            }
            true
        })
        .collect();
    assert_eq!(
        found, 1,
        "expected exactly one {what} (alias `{name}`); the inventory's type decls: {seen:#?}"
    );
    out
}

/// **The zenum golden — Nat.** The fixed-level, telescope-less emission
/// (the per-ctor InferType policy) vs probe-07's Nat.
#[test]
fn zenum_emission_matches_probe7_nat_golden() {
    let root = expanded_items(ZENUM_NAT_SURFACE);
    let mine = find_mod(&root, "Nat")
        .expect("the emission expands to pub mod Nat")
        .to_vec();
    let mine = mask_zenum_t4_additions(mine);
    assert_inventory_eq(mine, golden_zenum_items("Nat"), "probe-07 Nat");
}

// ══════════════════════════════════════════════════════════════════════════
// T5 — the decl zfn golden: probe-16's ListBinOp (the coord-scheme Pi)
// ══════════════════════════════════════════════════════════════════════════

/// The ListBinOp surface — the corpus's decl zfn use case (see
/// `crates/dtt-corpus/src/lib.rs`'s T5 block); keep the two in lockstep.
const DECL_ZFN_LISTBINOP_SURFACE: &str = r#"
    decl zfn ListBinOp<
        U: Universe,
        T: Type<U>,
        L1: List::AsTrait<U = U, T = T>,
        L2: List::AsTrait<U = U, T = T>
    >: List::AsTrait<U = U, T = T>;"#;

/// The probe-16 golden's ListBinOp subtree.
fn golden_decl_zfn_items() -> Vec<Item> {
    let golden_src = include_str!("../../../tmp/probe-16/pos.rs");
    let stream = TokenStream::from_str(golden_src).expect("pos.rs tokenizes");
    let tokens: Vec<TokenTree> = stream.into_iter().collect();
    let root = walk(&tokens);
    find_mod(&root, "ListBinOp")
        .unwrap_or_else(|| panic!("pos.rs declares pub mod ListBinOp"))
        .to_vec()
}

/// **The decl zfn golden (T5).** The emission for the ListBinOp surface
/// must carry the same item inventory as probe-16's hand-validated
/// ListBinOp — every module, trait (+ATBs), struct, impl head, and alias,
/// in the same nesting — modulo the path prefixes normalized by the
/// walker (`crate::univ::` → `dtt::`; the emission's `dtt::`-imports +
/// unqualified spellings match the golden's `use crate::univ::{..}`
/// spellings).
///
/// Plus **the grep assertion** (the spec's acceptance): no `LSucc` bound
/// appears anywhere in the emitted ListBinOp tokens — the coord fold has
/// no Succ node (p16 §7e ruling 1), so the p14 cap bound is DEAD and the
/// bounds ledger is empty (zero where-clauses on the Lambda blankets).
#[test]
fn decl_zfn_emission_matches_probe16_listbinop_golden() {
    let root = expanded_items(DECL_ZFN_LISTBINOP_SURFACE);
    let mine = find_mod(&root, "ListBinOp")
        .expect("the emission expands to pub mod ListBinOp")
        .to_vec();
    assert_inventory_eq(mine, golden_decl_zfn_items(), "probe-16 ListBinOp");

    // THE grep assertion — over the raw emitted tokens (not the walked
    // inventory): zero `LSucc`/`Succ`/`where` anywhere.
    let stream = TokenStream::from_str(DECL_ZFN_LISTBINOP_SURFACE).expect("the fixture tokenizes");
    let block = {
        let mut cursor = crate::parse::Cursor::new(stream);
        crate::parse::parse_dtt_block(&mut cursor).expect("the fixture surface parses")
    };
    assert_eq!(block.nodes.len(), 1, "the fixture surface is one node");
    let plan = crate::analyze::plan_node(&block.nodes[0]).expect("the fixture surface analyzes");
    let tokens = crate::emit::emit_node(&plan).to_string();
    assert!(!tokens.contains("LSucc"), "an LSucc bound leaked into: {tokens}");
    assert!(!tokens.contains("Succ"), "a Succ node leaked into: {tokens}");
    assert!(!tokens.contains("where"), "a where-clause leaked into: {tokens}");
}

// ══════════════════════════════════════════════════════════════════════════
// T6 — the zfn golden: probe-16's Concat (the subscription)
// ══════════════════════════════════════════════════════════════════════════

/// The Concat surface — the corpus's zfn use case (see
/// `crates/dtt-corpus/src/lib.rs`'s T6 block); keep the two in lockstep.
const ZFN_CONCAT_SURFACE: &str = r#"
    zfn Concat: ListBinOp<
        U: Universe,
        T: Type<U>,
        L1: List::AsTrait<U = U, T = T>,
        L2: List::AsTrait<U = U, T = T>
    > {
        match L1 as List::AsTrait<U = U, T = T> {
            List::Nil<U, T> => L2,
            List::Cons<Head: TypeCheck<T>, Tail: List::AsTrait<U = U, T = T>> =>
                List::Cons<U, T, Head, Concat::Apply<Tail, L2>>,
        }
    }"#;

/// The probe-16 golden's Concat subtree.
fn golden_zfn_items() -> Vec<Item> {
    let golden_src = include_str!("../../../tmp/probe-16/pos.rs");
    let stream = TokenStream::from_str(golden_src).expect("pos.rs tokenizes");
    let tokens: Vec<TokenTree> = stream.into_iter().collect();
    let root = walk(&tokens);
    find_mod(&root, "Concat")
        .unwrap_or_else(|| panic!("pos.rs declares pub mod Concat"))
        .to_vec()
}

/// **The zfn golden (T6).** The emission for the Concat surface must carry
/// the same item inventory as probe-16's hand-validated Concat — every
/// struct, impl head, ATB, GAT, and alias, in the same nesting — modulo
/// the path prefixes normalized by the walker (`crate::univ::` → `dtt::`;
/// the emission's `dtt::`-imports + the 2-segment `{Domain}::` spellings
/// match the golden's `use crate::{..}` spellings).
///
/// **The where-clause pins** (the walker skips where-clauses by design):
/// the golden's two FORCED deviations are pinned as raw strings — the RECURSION
/// CLAUSE on the Cons arm's decl-family impl and the **p16 CASCADE BOUND**
/// on its ctor-keyed TMD impl (rustc's own suggested clause,
/// err-pos-pass1-specform.txt) — one clause, two occurrences, pinned
/// verbatim:
///
/// ```text
/// InputRec<Tail, L2>: ListBinOp::TypeMotiveDomain<U, T, M>
/// ```
#[test]
fn zfn_emission_matches_probe16_concat_golden() {
    let root = expanded_items(ZFN_CONCAT_SURFACE);
    let mine = find_mod(&root, "Concat")
        .expect("the emission expands to pub mod Concat")
        .to_vec();
    assert_inventory_eq(mine, golden_zfn_items(), "probe-16 Concat");

    // ── the where-clause pins (over the raw emitted tokens): exactly the
    //    two forced clauses — the absorber + the cascade — nothing else.
    let stream = TokenStream::from_str(ZFN_CONCAT_SURFACE).expect("the fixture tokenizes");
    let block = {
        let mut cursor = crate::parse::Cursor::new(stream);
        crate::parse::parse_dtt_block(&mut cursor).expect("the fixture surface parses")
    };
    assert_eq!(block.nodes.len(), 1, "the fixture surface is one node");
    let plan = crate::analyze::plan_node(&block.nodes[0]).expect("the fixture surface analyzes");
    let tokens = crate::emit::emit_node(&plan).to_string();
    let clause = "InputRec < Tail , L2 > : ListBinOp :: TypeMotiveDomain < U , T , M >";
    assert_eq!(
        tokens.matches(clause).count(),
        2,
        "the recursion clause + the cascade bound must both appear verbatim:\n{tokens}"
    );
    assert_eq!(
        tokens.matches("where").count(),
        2,
        "exactly the two clauses (the family impl's + the TMD cascade):\n{tokens}"
    );
}

fn golden_schema_items() -> Vec<Item> {
    let golden_src = include_str!("../../../tmp/probe-10/pos.rs");
    let stream = TokenStream::from_str(golden_src).expect("pos.rs tokenizes");
    let tokens: Vec<TokenTree> = stream.into_iter().collect();
    let root = walk(&tokens);
    let schema = find_mod(&root, "Schema").expect("pos.rs declares pub mod Schema");
    schema.to_vec()
}

/// **The golden structural test (T3).** The emission for the Schema surface
/// must carry the same item inventory as the hand-validated probe-10
/// emission — every module, trait (+ATBs), struct, impl head, and alias,
/// in the same nesting; the only permitted differences are path prefixes
/// (normalized here: `crate::univ::` → `dtt::`) and ONE pinned coord-alias
/// substitution (below — the 2026-10-26 author ruling).
#[test]
fn zstruct_emission_matches_probe10_golden() {
    // The emission expands to exactly one domain module; the golden's
    // `Schema` is one module among pos.rs's many — compare the two
    // subtrees.
    let mine_root = expanded_items(SCHEMA_SURFACE);
    let mine = find_mod(&mine_root, "Schema")
        .expect("the emission expands to pub mod Schema")
        .to_vec();

    // THE PINNED COORD-ALIAS SUBSTITUTION (the 2026-10-26 author ruling):
    // zstruct mod-root projections are coord-named UNIFORMLY — every coord
    // mints `pub type {Coord}<D> = <D as AsTrait>::{Coord};`, exactly like
    // the members. Probe-10:676's `pub type Entity<D> = <D as AsTrait>::E;`
    // is a hand-written anomaly, inconsistent with its own member lines
    // (677-679, which project under the member's own name) — the ruling
    // supersedes it. Both sides drop their coord aliases here (same
    // mechanism as the E0210 pin's `drop_impl_by_head`); the emission's
    // `E<D>`/`V<D>` spellings are pinned verbatim below.
    let golden = drop_type_alias_by_name(
        golden_schema_items(),
        "Entity",
        "the golden's anomalous `Entity<D>` coord alias (probe-10:676)",
    );
    let mine = drop_type_alias_by_name(mine, "E", "the emission's `E<D>` coord alias");
    let mine = drop_type_alias_by_name(mine, "V", "the emission's `V<D>` coord alias");
    assert_inventory_eq(mine, golden, "probe-10 Schema");

    // ── the E/V pins (over the raw emitted tokens): the ruled uniform
    //    spellings, verbatim, exactly once each.
    let stream = TokenStream::from_str(SCHEMA_SURFACE).expect("the fixture surface tokenizes");
    let block = {
        let mut cursor = crate::parse::Cursor::new(stream);
        crate::parse::parse_dtt_block(&mut cursor).expect("the fixture surface parses")
    };
    assert_eq!(block.nodes.len(), 1, "the fixture surface is one node");
    let plan = crate::analyze::plan_node(&block.nodes[0]).expect("the fixture surface analyzes");
    let tokens = crate::emit::emit_node(&plan).to_string();
    for coord in ["E", "V"] {
        let pin = format!("pub type {coord} < D > = < D as AsTrait > :: {coord} ;");
        assert_eq!(
            tokens.matches(&pin).count(),
            1,
            "the ruled uniform coord alias `{coord}<D>` must appear verbatim:\n{tokens}"
        );
    }
}
