//! The golden structural test (T3 acceptance): the zstruct emission for the
//! Schema surface vs `tmp/probe-10/pos.rs`'s hand-validated `Schema` —
//! **item-set equality, not byte equality**: modules, traits (with their
//! ATBs), structs, impl heads, and aliases, in the same nesting. Spans and
//! path prefixes differ by construction (the probe was a single file:
//! its `crate::univ::Type` is the emission's `dtt::Type`; the emitted
//! module also carries the span/allow plumbing the probe took from
//! file-level attributes), so the walker compares *normalized inventories*
//! — every item name and every impl/trait head string, with the kernel
//! path prefix rewritten.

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

fn expanded_schema_items() -> Vec<Item> {
    let stream =
        TokenStream::from_str(SCHEMA_SURFACE).expect("the fixture surface tokenizes");
    let block = {
        let mut cursor = crate::parse::Cursor::new(stream);
        crate::parse::parse_dtt_block(&mut cursor).expect("the fixture surface parses")
    };
    // one zstruct node → analyze → emit, straight through the pipeline
    // (no rustc involvement — the comparison is over the emitted tokens).
    let node = &block.nodes[0];
    let plan = crate::analyze::plan_node(node).expect("the fixture surface analyzes");
    let tokens: Vec<TokenTree> = crate::emit::emit_node(&plan).into_iter().collect();
    walk(&tokens)
}

fn golden_schema_items() -> Vec<Item> {
    let golden_src = include_str!("../../../tmp/probe-10/pos.rs");
    let stream = TokenStream::from_str(golden_src).expect("pos.rs tokenizes");
    let tokens: Vec<TokenTree> = stream.into_iter().collect();
    let root = walk(&tokens);
    let schema = find_mod(&root, "Schema").expect("pos.rs declares pub mod Schema");
    schema.to_vec()
}

/// **The golden structural test.** The emission for the Schema surface
/// must carry the same item inventory as the hand-validated probe-10
/// emission — every module, trait (+ATBs), struct, impl head, and alias,
/// in the same nesting; the only permitted differences are path prefixes
/// (normalized here: `crate::univ::` → `dtt::`).
#[test]
fn zstruct_emission_matches_probe10_golden() {
    // The emission expands to exactly one domain module; the golden's
    // `Schema` is one module among pos.rs's many — compare the two
    // subtrees.
    let mine_root = expanded_schema_items();
    let mine = find_mod(&mine_root, "Schema")
        .expect("the emission expands to pub mod Schema")
        .to_vec();
    let golden = golden_schema_items();

    let mut mine_s = String::new();
    render(&mine, 0, &mut mine_s);
    let mut golden_s = String::new();
    render(&golden, 0, &mut golden_s);

    assert_eq!(
        mine_s, golden_s,
        "\n── emitted (mine) vs golden (probe-10) inventories differ ──\n\
         mine:\n{mine_s}\ngolden:\n{golden_s}\n"
    );
}
