//! Zero-dependency JSON serializer for `du_t3::program!` [`MacroIR`] snapshots.
//!
//! Emitted when `DU_T3_DUMP_IR` is set (by `cargo du-t3 analysis --stage macro`)
//! via `Dtt::MacroIrMeta`, so normal builds emit zero tokens and pay zero
//! overhead while `cargo du-t3` collects every invocation purely through
//! trait-system reflection.

use proc_macro2::TokenStream;
use quote::quote;

use crate::syntax::{
    Arg, Arm, Attach, Body, Ctor, CtorField, DeclZfn, ExternItem, ImplBlock, ImplItem, ImplKind,
    Item, Let, LifetimeParam, LitItem, MacroDef, Match, Param, RustFn, RustImpl, RustItem,
    StructItem, StructLit, UseItem, UseKind, UseLeaf, Zenum, Zfn, Zstruct,
};

/// Lossless syntax-level Macro IR for a single `du_t3::program!` invocation.
///
/// Wraps the parsed [`Item`] slice directly and serializes every field of
/// every syntax AST node without dropping or summarizing any construct.
pub struct MacroIR<'a> {
    /// Parsed top-level items in declaration order.
    pub items: &'a [Item],
}

impl<'a> MacroIR<'a> {
    /// Construct a [`MacroIR`] view over a parsed `program!` item slice.
    pub fn new(items: &'a [Item]) -> Self {
        Self { items }
    }

    /// Serialize the entire [`MacroIR`] losslessly into JSON.
    pub fn to_json(&self) -> String {
        let entries = json_array(self.items.iter().map(item_to_json));
        format!("{{\"items\":{entries}}}")
    }
}

/// Escape a string as a JSON string literal (including surrounding quotes).
fn json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let hex = format!("\\u{:04x}", c as u32);
                out.push_str(&hex);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Serialize an optional JSON value, emitting `"null"` for `None`.
fn json_opt_str(s: Option<&str>) -> String {
    match s {
        Some(v) => json_str(v),
        None => "null".to_string(),
    }
}

/// Normalize `proc_macro2::TokenStream::to_string()` output by collapsing
/// whitespace runs (including embedded `\n` line breaks) outside string
/// literals and tightening spacing around `::`, `<`, `>`, `,`, `;`, `(`, `)`.
fn format_ts(ts: &TokenStream) -> String {
    let raw = ts.to_string();
    let mut collapsed = String::with_capacity(raw.len());
    let mut in_str = false;
    let mut escaped = false;
    let mut pending_ws = false;
    for ch in raw.chars() {
        if in_str {
            collapsed.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        if ch == '"' {
            if pending_ws && !collapsed.is_empty() {
                collapsed.push(' ');
            }
            pending_ws = false;
            in_str = true;
            collapsed.push(ch);
        } else if ch.is_whitespace() {
            pending_ws = true;
        } else {
            if pending_ws && !collapsed.is_empty() {
                collapsed.push(' ');
            }
            pending_ws = false;
            collapsed.push(ch);
        }
    }

    let bytes = collapsed.as_bytes();
    let mut out = String::with_capacity(collapsed.len());
    in_str = false;
    escaped = false;
    let mut i = 0;
    while i < bytes.len() {
        let ch = collapsed[i..].chars().next().unwrap_or(' ');
        let step = ch.len_utf8();
        if in_str {
            out.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_str = false;
            }
            i += step;
            continue;
        }
        if ch == '"' {
            in_str = true;
            out.push(ch);
            i += step;
            continue;
        }
        if ch == ' ' {
            let prev = out.chars().last();
            let rest = &collapsed[i + 1..];
            let next_is_double_colon = rest.starts_with("::");
            let prev_is_double_colon = out.ends_with("::");
            let next = rest.chars().next();
            let drop_space = prev_is_double_colon
                || next_is_double_colon
                || matches!(prev, Some('<' | '('))
                || matches!(next, Some(',' | ';' | '>' | ')' | ':'))
                || (matches!(next, Some('<'))
                    && matches!(prev, Some(c) if c.is_alphanumeric() || c == '_'))
                || (matches!(next, Some('('))
                    && matches!(prev, Some('!')));
            if !drop_space {
                out.push(' ');
            }
            i += step;
            continue;
        }
        out.push(ch);
        i += step;
    }
    out
}

/// Serialize a `TokenStream` as a normalized JSON string.
fn json_ts(ts: &TokenStream) -> String {
    json_str(&format_ts(ts))
}

/// Serialize an optional `TokenStream` as a normalized JSON string or `null`.
fn json_opt_ts(ts: Option<&TokenStream>) -> String {
    match ts {
        Some(v) => json_ts(v),
        None => "null".to_string(),
    }
}

/// Serialize a slice of `Ident` path segments as a JSON string array.
fn json_path(segs: &[proc_macro2::Ident]) -> String {
    json_array(segs.iter().map(|i| json_str(&i.to_string())))
}

/// Format a comma-separated JSON array from an iterator of pre-serialized JSON items.
fn json_array(items: impl IntoIterator<Item = String>) -> String {
    let mut out = String::from("[");
    let mut first = true;
    for item in items {
        if !first {
            out.push(',');
        }
        first = false;
        out.push_str(&item);
    }
    out.push(']');
    out
}

/// Serialize a [`LifetimeParam`].
fn lifetime_to_json(lt: &LifetimeParam) -> String {
    format!(
        "{{\"name\":{},\"bound\":{}}}",
        json_str(&lt.name.to_string()),
        json_opt_ts(lt.bound.as_ref())
    )
}

/// Serialize a [`Param`].
fn param_to_json(p: &Param) -> String {
    format!(
        "{{\"name\":{},\"bound\":{}}}",
        json_str(&p.name.to_string()),
        json_ts(&p.bound)
    )
}

/// Serialize an [`Arg`].
fn arg_to_json(a: &Arg) -> String {
    match a {
        Arg::Typed { name, bound } => format!(
            "{{\"kind\":\"typed\",\"name\":{},\"bound\":{}}}",
            json_str(&name.to_string()),
            json_ts(bound)
        ),
        Arg::Bare { tokens } => format!(
            "{{\"kind\":\"bare\",\"tokens\":{}}}",
            json_ts(tokens)
        ),
    }
}

/// Serialize a [`UseKind`].
fn use_kind_str(kind: UseKind) -> &'static str {
    kind.display_name()
}

/// Serialize a [`UseLeaf`].
fn use_leaf_to_json(leaf: &UseLeaf) -> String {
    let alias = leaf.alias.as_ref().map(ToString::to_string);
    format!(
        "{{\"leading_colon\":{},\"prefix\":{},\"name\":{},\"kind\":{},\"alias\":{}}}",
        leaf.leading_colon,
        json_path(&leaf.prefix),
        json_str(&leaf.name.to_string()),
        json_str(use_kind_str(leaf.kind)),
        json_opt_str(alias.as_deref())
    )
}

/// Serialize a [`UseItem`].
fn use_item_to_json(u: &UseItem) -> String {
    let leaves = json_array(u.leaves.iter().map(use_leaf_to_json));
    format!(
        "{{\"kind\":\"use\",\"is_pub\":{},\"leaves\":{leaves}}}",
        u.is_pub
    )
}

/// Serialize an [`ExternItem`].
fn extern_item_to_json(e: &ExternItem) -> String {
    let leaves = json_array(e.leaves.iter().map(use_leaf_to_json));
    format!("{{\"kind\":\"extern\",\"leaves\":{leaves}}}")
}

/// Serialize a [`CtorField`].
fn ctor_field_to_json(f: &CtorField) -> String {
    format!(
        "{{\"name\":{},\"ty\":{}}}",
        json_str(&f.name.to_string()),
        json_ts(&f.ty)
    )
}

/// Serialize a [`Ctor`].
fn ctor_to_json(c: &Ctor) -> String {
    let args = json_array(c.args.iter().map(arg_to_json));
    let runtime_fields = json_array(c.runtime_fields.iter().map(ctor_field_to_json));
    format!(
        "{{\"name\":{},\"args\":{args},\"runtime_fields\":{runtime_fields},\"ret\":{}}}",
        json_str(&c.name.to_string()),
        json_opt_ts(c.ret.as_ref())
    )
}

/// Serialize a [`Zenum`].
fn zenum_to_json(z: &Zenum) -> String {
    let lifetimes = json_array(z.lifetimes.iter().map(lifetime_to_json));
    let params = json_array(z.params.iter().map(param_to_json));
    let indices = json_array(z.indices.iter().map(param_to_json));
    let ctors = json_array(z.ctors.iter().map(ctor_to_json));
    format!(
        "{{\"kind\":\"zenum\",\"name\":{},\"lifetimes\":{lifetimes},\"params\":{params},\"indices\":{indices},\"ctors\":{ctors}}}",
        json_str(&z.name.to_string())
    )
}

/// Serialize a [`StructItem`].
fn struct_item_to_json(item: &StructItem) -> String {
    match item {
        StructItem::Type {
            name,
            generics,
            generic_args,
            bound,
            where_clause,
            default_ty,
        } => {
            let gargs = json_array(generic_args.iter().map(json_ts));
            format!(
                "{{\"kind\":\"type\",\"name\":{},\"generics\":{},\"generic_args\":{gargs},\"bound\":{},\"where_clause\":{},\"default_ty\":{}}}",
                json_str(&name.to_string()),
                json_ts(generics),
                json_ts(bound),
                json_ts(where_clause),
                json_ts(default_ty)
            )
        }
        StructItem::Const {
            name,
            ty,
            default_val,
        } => format!(
            "{{\"kind\":\"const\",\"name\":{},\"ty\":{},\"default_val\":{}}}",
            json_str(&name.to_string()),
            json_ts(ty),
            json_opt_ts(default_val.as_ref())
        ),
        StructItem::Fn {
            name,
            sig,
            default_body,
        } => format!(
            "{{\"kind\":\"fn\",\"name\":{},\"sig\":{},\"default_body\":{}}}",
            json_str(&name.to_string()),
            json_ts(sig),
            json_opt_ts(default_body.as_ref())
        ),
    }
}

/// Serialize a [`Zstruct`].
fn zstruct_to_json(s: &Zstruct) -> String {
    let lifetimes = json_array(s.lifetimes.iter().map(lifetime_to_json));
    let params = json_array(s.params.iter().map(param_to_json));
    let where_preds = json_array(s.where_preds.iter().map(json_ts));
    let items = json_array(s.items.iter().map(struct_item_to_json));
    format!(
        "{{\"kind\":\"zstruct\",\"name\":{},\"lifetimes\":{lifetimes},\"params\":{params},\"where_preds\":{where_preds},\"items\":{items}}}",
        json_str(&s.name.to_string())
    )
}

/// Serialize a [`DeclZfn`].
fn decl_zfn_to_json(d: &DeclZfn) -> String {
    let lifetimes = json_array(d.lifetimes.iter().map(lifetime_to_json));
    let targs = json_array(d.targs.iter().map(param_to_json));
    let indices = json_array(d.indices.iter().map(param_to_json));
    let iargs = json_array(d.iargs.iter().map(param_to_json));
    let where_preds = json_array(d.where_preds.iter().map(json_ts));
    format!(
        "{{\"kind\":\"decl_zfn\",\"attrs\":{},\"name\":{},\"lifetimes\":{lifetimes},\"targs\":{targs},\"indices\":{indices},\"iargs\":{iargs},\"ret\":{},\"where_preds\":{where_preds}}}",
        json_ts(&d.attrs),
        json_str(&d.name.to_string()),
        json_ts(&d.ret)
    )
}

/// Serialize a [`LitItem`].
fn lit_item_to_json(item: &LitItem) -> String {
    match item {
        LitItem::Type {
            name,
            generics,
            rhs,
            where_clause,
        } => format!(
            "{{\"kind\":\"type\",\"name\":{},\"generics\":{},\"rhs\":{},\"where_clause\":{}}}",
            json_str(&name.to_string()),
            json_ts(generics),
            json_ts(rhs),
            json_ts(where_clause)
        ),
        LitItem::Const { name, ty, rhs } => format!(
            "{{\"kind\":\"const\",\"name\":{},\"ty\":{},\"rhs\":{}}}",
            json_str(&name.to_string()),
            json_ts(ty),
            json_ts(rhs)
        ),
        LitItem::Fn { name, sig, body } => format!(
            "{{\"kind\":\"fn\",\"name\":{},\"sig\":{},\"body\":{}}}",
            json_str(&name.to_string()),
            json_ts(sig),
            json_ts(body)
        ),
    }
}

/// Serialize a [`StructLit`].
fn struct_lit_to_json(sl: &StructLit) -> String {
    let targs = json_array(sl.targs.iter().map(json_ts));
    let items = json_array(sl.items.iter().map(lit_item_to_json));
    format!(
        "{{\"kind\":\"struct_lit\",\"domain\":{},\"targs\":{targs},\"items\":{items}}}",
        json_path(&sl.dom)
    )
}

/// Serialize a [`Let`] binding.
fn let_to_json(l: &Let) -> String {
    let rhs_body = match &l.rhs_body {
        Some(rb) => body_to_json(rb),
        None => "null".to_string(),
    };
    format!(
        "{{\"name\":{},\"bound\":{},\"rhs\":{},\"rhs_body\":{rhs_body}}}",
        json_str(&l.name.to_string()),
        json_ts(&l.bound),
        json_ts(&l.rhs)
    )
}

/// Serialize a match [`Arm`].
fn arm_to_json(a: &Arm) -> String {
    let args = json_array(a.args.iter().map(arg_to_json));
    format!(
        "{{\"ctor\":{},\"args\":{args},\"body\":{}}}",
        json_path(&a.ctor),
        body_to_json(&a.body)
    )
}

/// Serialize a [`Match`].
fn match_to_json(m: &Match) -> String {
    let arms = json_array(m.arms.iter().map(arm_to_json));
    format!(
        "{{\"kind\":\"match\",\"scrut\":{},\"ty\":{},\"arms\":{arms}}}",
        json_ts(&m.scrut),
        json_opt_ts(m.ty.as_ref())
    )
}

/// Serialize a [`Body`] tree losslessly into JSON.
fn body_to_json(b: &Body) -> String {
    match b {
        Body::Expr(ts) => format!(
            "{{\"kind\":\"expr\",\"tokens\":{}}}",
            json_ts(ts)
        ),
        Body::Impossible(_) => "{\"kind\":\"impossible\"}".to_string(),
        Body::Match(m) => match_to_json(m),
        Body::Lets(lets, tail) => {
            let ls = json_array(lets.iter().map(let_to_json));
            format!(
                "{{\"kind\":\"block\",\"lets\":{ls},\"tail\":{}}}",
                body_to_json(tail)
            )
        }
        Body::StructLit(sl) => struct_lit_to_json(sl),
    }
}

/// Serialize a [`Zfn`] item losslessly into JSON.
fn zfn_to_json(z: &Zfn) -> String {
    let lifetimes = json_array(z.lifetimes.iter().map(lifetime_to_json));
    let params = json_array(z.args.iter().map(param_to_json));
    let where_preds = json_array(z.where_preds.iter().map(json_ts));
    let uses = json_array(z.uses.iter().map(json_ts));
    format!(
        "{{\"kind\":\"zfn\",\"attrs\":{},\"name\":{},\"lifetimes\":{lifetimes},\"params\":{params},\"ret\":{},\"where_preds\":{where_preds},\"uses\":{uses},\"body\":{}}}",
        json_ts(&z.attrs),
        json_str(&z.name.to_string()),
        json_ts(&z.ret),
        body_to_json(&z.body)
    )
}

/// Serialize a [`MacroDef`].
fn macro_def_to_json(m: &MacroDef) -> String {
    format!(
        "{{\"kind\":\"macro\",\"attrs\":{},\"is_pub\":{},\"name\":{},\"body\":{}}}",
        json_ts(&m.attrs),
        m.is_pub,
        json_str(&m.name.to_string()),
        json_ts(&m.body)
    )
}

/// Serialize a [`RustItem`].
fn rust_item_to_json(r: &RustItem) -> String {
    format!(
        "{{\"kind\":\"rust\",\"attrs\":{},\"tokens\":{}}}",
        json_ts(&r.attrs),
        json_ts(&r.tokens)
    )
}

/// Serialize an [`ImplItem`].
fn impl_item_to_json(item: &ImplItem) -> String {
    match item {
        ImplItem::Macro(m) => macro_def_to_json(m),
        ImplItem::Zfn(z) => zfn_to_json(z),
        ImplItem::Rust(r) => rust_item_to_json(r),
    }
}

/// Serialize an [`ImplBlock`].
fn impl_block_to_json(imp: &ImplBlock) -> String {
    let lifetimes = json_array(imp.lifetimes.iter().map(lifetime_to_json));
    let params = json_array(imp.params.iter().map(param_to_json));
    let dom_kind = match imp.kind {
        ImplKind::Zenum => "zenum",
        ImplKind::Zstruct => "zstruct",
    };
    let target_args = json_array(imp.target_args.iter().map(json_ts));
    let items = json_array(imp.items.iter().map(impl_item_to_json));
    format!(
        "{{\"kind\":\"impl_dom\",\"lifetimes\":{lifetimes},\"params\":{params},\"dom_kind\":{},\"target\":{},\"target_args\":{target_args},\"items\":{items}}}",
        json_str(dom_kind),
        json_str(&imp.target.to_string())
    )
}

/// Serialize an [`Attach`].
fn attach_to_json(a: &Attach) -> String {
    let lifetimes = json_array(a.lifetimes.iter().map(lifetime_to_json));
    let params = json_array(a.params.iter().map(param_to_json));
    let sig_targs = json_array(a.sig_targs.iter().map(|(opt_name, ts)| {
        let name = opt_name.as_ref().map(ToString::to_string);
        format!(
            "{{\"name\":{},\"value\":{}}}",
            json_opt_str(name.as_deref()),
            json_ts(ts)
        )
    }));
    let sig_indices = json_array(a.sig_indices.iter().map(|(name, ts)| {
        format!(
            "{{\"name\":{},\"value\":{}}}",
            json_str(&name.to_string()),
            json_ts(ts)
        )
    }));
    let where_preds = json_array(a.where_preds.iter().map(json_ts));
    format!(
        "{{\"kind\":\"attach\",\"attrs\":{},\"lifetimes\":{lifetimes},\"params\":{params},\"sig_path\":{},\"sig_targs\":{sig_targs},\"sig_indices\":{sig_indices},\"iarg_names\":{},\"target_path\":{},\"target_expr\":{},\"where_preds\":{where_preds}}}",
        json_ts(&a.attrs),
        json_path(&a.sig_path),
        json_path(&a.iarg_names),
        json_path(&a.target_path),
        json_ts(&a.target_expr)
    )
}

/// Serialize a [`RustImpl`].
fn rust_impl_to_json(r: &RustImpl) -> String {
    format!(
        "{{\"kind\":\"rust_impl\",\"attrs\":{},\"header\":{},\"body\":{}}}",
        json_ts(&r.attrs),
        json_ts(&r.header),
        json_ts(&r.body)
    )
}

/// Serialize a [`RustFn`].
fn rust_fn_to_json(f: &RustFn) -> String {
    format!(
        "{{\"kind\":\"rust_fn\",\"attrs\":{},\"header\":{},\"body\":{}}}",
        json_ts(&f.attrs),
        json_ts(&f.header),
        json_ts(&f.body)
    )
}

/// Serialize a single top-level [`Item`].
fn item_to_json(item: &Item) -> String {
    match item {
        Item::Use(u) => use_item_to_json(u),
        Item::Extern(e) => extern_item_to_json(e),
        Item::Zenum(z) => zenum_to_json(z),
        Item::Zstruct(s) => zstruct_to_json(s),
        Item::DeclZfn(d) => decl_zfn_to_json(d),
        Item::Zfn(z) => zfn_to_json(z),
        Item::Impl(imp) => impl_block_to_json(imp),
        Item::Attach(a) => attach_to_json(a),
        Item::RustImpl(r) => rust_impl_to_json(r),
        Item::RustFn(f) => rust_fn_to_json(f),
    }
}

/// Emit the `Dtt::MacroIrMeta` marker module when `DU_T3_DUMP_IR` is set
/// by `cargo du-t3 analysis --stage macro`. Normal builds emit zero tokens
/// and never trigger `unexpected_cfgs` warnings.
pub fn emit_macro_ir_meta(items: &[Item], seq: usize) -> TokenStream {
    if items.is_empty() || std::env::var_os("DU_T3_DUMP_IR").is_none() {
        return TokenStream::new();
    }
    let json = MacroIR::new(items).to_json();
    let mod_id = quote::format_ident!("__du_t3_macro_ir_{seq}");
    quote! {
        #[allow(non_snake_case, non_camel_case_types, dead_code)]
        pub mod #mod_id {
            /// Marker type carrying this `du_t3::program!` block's Macro IR JSON.
            pub struct Ir;
            impl ::du_t3::Dtt::MacroIrMeta for Ir {
                const JSON: &'static str = #json;
            }
        }
    }
}
