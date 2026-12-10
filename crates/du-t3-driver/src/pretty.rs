//! Shared pretty printer translating lowered `rustc` types back into clean
//! surface DTT syntax.
//!
//! [`pretty_dtt_string`] is pure-string and always available, so MCP/LSP
//! callers and the structured renderers share one implementation. The
//! `Ty` / `TraitRef` renderers are gated behind the `driver` feature because
//! they need a `TyCtxt`.
//!
//! Rendering folds the uniform `{formation, intro, elim, conv}` ABI back into
//! surface syntax. Both the unprefixed stdlib domains (`Nat`, `Fin`, `List`,
//! `Vec`) and the uniformly prefixed ones (`TNat`, `TFin`, `TList`, `TVec`)
//! are recognized:
//! - Peano `Nat` / `TNat` chains become `Nat::lit!(n)` / `TNat::lit!(n)`.
//! - `Fin` / `TFin` indices become `Fin::lit!(i below n)` /
//!   `TFin::lit!(i below n)`.
//! - Closed `List` / `TList` and `Vec` / `TVec` chains become
//!   `List::lit![T; ...]` / `TList::lit![T; ...]` and `Vec::lit![T; ...]` /
//!   `TVec::lit![T; ...]`.
//! - `<() as Fn::CanCall<...>>::Out` projections become `Fn::Call<...>`.
//! - `<Fn::InputArgs<...> as Fn::Domain>::Out` projections become
//!   `Fn::Call<...>`.
//! - `<F::InputArgs<...> as Sig::Domain>::Out` projections become
//!   `Sig::Apply<..., F, ...>` when the signature's type-argument count is
//!   recoverable (`driver`-gated renderer).
//! - `<V as Dom::HasElim<...>>::Idx` projections become `V::Idx`.

const ABI_SEGMENTS: [&str; 4] = ["::intro::", "::formation::", "::elim::", "::conv::"];

/// Whether a module path names the Peano `Nat` / `TNat` domain.
fn is_nat_prefix(prefix: &str) -> bool {
    prefix == "Nat"
        || prefix.ends_with("::Nat")
        || prefix == "TNat"
        || prefix.ends_with("::TNat")
}

/// Whether a module path names the `Fin` / `TFin` domain.
#[cfg(feature = "driver")]
fn is_fin_prefix(prefix: &str) -> bool {
    prefix == "Fin"
        || prefix.ends_with("::Fin")
        || prefix == "TFin"
        || prefix.ends_with("::TFin")
}

/// Whether a module path names the `List` / `TList` domain.
#[cfg(feature = "driver")]
fn is_list_prefix(prefix: &str) -> bool {
    prefix == "List"
        || prefix.ends_with("::List")
        || prefix == "TList"
        || prefix.ends_with("::TList")
}

/// Whether a module path names the `Vec` / `TVec` domain.
#[cfg(feature = "driver")]
fn is_vec_prefix(prefix: &str) -> bool {
    prefix == "Vec"
        || prefix.ends_with("::Vec")
        || prefix == "TVec"
        || prefix.ends_with("::TVec")
}

/// Strip the internal uniform-ABI submodule segments from a formatted Rust
/// path/type string.
fn strip_abi_segments(raw: &str) -> String {
    let mut out = raw.to_string();
    for segment in ABI_SEGMENTS {
        out = out.replace(segment, "::");
    }
    out
}

/// Whether the angle bracket at `i` is the second half of an arrow (`->` or
/// `=>`) rather than a delimiter.
fn is_arrow(chars: &[char], i: usize) -> bool {
    i > 0 && matches!(chars[i - 1], '-' | '=')
}

/// Find the `>` matching the `<` at `open`.
fn matching_angle(chars: &[char], open: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut i = open;
    while i < chars.len() {
        match chars[i] {
            '<' if !is_arrow(chars, i) => depth += 1,
            '>' if !is_arrow(chars, i) => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// Byte-index variant of [`matching_angle`], shared with the Phase 3 emitter.
///
/// Returns the byte offset of the `>` matching the `<` at `open_byte`, skipping
/// arrow tails (`->`, `=>`) so function-pointer types such as `fn() -> X` do
/// not prematurely close an angle bracket.
#[cfg(feature = "driver")]
pub(crate) fn matching_angle_str(s: &str, open_byte: usize) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut depth = 0usize;
    let mut i = open_byte;
    while i < bytes.len() {
        match bytes[i] {
            b'<' if !(i > 0 && matches!(bytes[i - 1], b'-' | b'=')) => depth += 1,
            b'>' if !(i > 0 && matches!(bytes[i - 1], b'-' | b'=')) => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// Find the byte/char index of the top-level ` as ` separator inside `chars`.
fn find_top_level_as(chars: &[char]) -> Option<usize> {
    let mut depth = 0usize;
    let mut i = 0;
    while i + 3 < chars.len() {
        match chars[i] {
            '<' if !is_arrow(chars, i) => depth += 1,
            '>' if !is_arrow(chars, i) => depth = depth.saturating_sub(1),
            _ => {}
        }
        if depth == 0
            && chars[i] == ' '
            && chars[i + 1] == 'a'
            && chars[i + 2] == 's'
            && chars[i + 3] == ' '
        {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// Find `needle` at angle-bracket depth zero, returning its index.
fn find_top_level(chars: &[char], needle: &str) -> Option<usize> {
    let needle: Vec<char> = needle.chars().collect();
    let mut depth = 0usize;
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '<' if !is_arrow(chars, i) => depth += 1,
            '>' if !is_arrow(chars, i) => depth = depth.saturating_sub(1),
            _ => {}
        }
        if depth == 0 && chars[i..].starts_with(&needle) {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// Split a path ending in `::<name><args...>` at depth zero, returning the
/// prefix path and the argument list (empty when no `<...>` is written).
fn split_trait_path<'a>(chars: &'a [char], name: &str) -> Option<(&'a [char], &'a [char])> {
    let needle = format!("::{name}");
    let idx = find_top_level(chars, &needle)?;
    let open = idx + needle.chars().count();
    let path = &chars[..idx];
    if open < chars.len() && chars[open] == '<' {
        let close = matching_angle(chars, open)?;
        Some((path, &chars[open + 1..close]))
    } else if open == chars.len() {
        Some((path, &[]))
    } else {
        None
    }
}

/// Split a self type ending in `...::InputArgs<...>` into its prefix and the
/// input argument list.
fn split_input_args(chars: &[char]) -> Option<(&[char], &[char])> {
    let needle = "::InputArgs";
    let idx = find_top_level(chars, needle)?;
    let open = idx + needle.chars().count();
    let path = &chars[..idx];
    if open < chars.len() && chars[open] == '<' {
        let close = matching_angle(chars, open)?;
        Some((path, &chars[open + 1..close]))
    } else if open == chars.len() {
        Some((path, &[]))
    } else {
        None
    }
}

/// Render a direct call `Base::Call<args...>`.
fn render_call(base: &str, args: &str) -> String {
    if args.is_empty() {
        format!("{base}::Call")
    } else {
        format!("{base}::Call<{args}>")
    }
}

/// Fold `<F as Sig::AsTrait<TArgs...>>::InputArgs<Args...>` into
/// `Sig::Apply<TArgs..., F, Args...>`.
fn render_signature_apply(sig: &str, self_str: &str, args: &str) -> String {
    let chars: Vec<char> = self_str.trim().chars().collect();
    if chars.first() != Some(&'<') {
        return render_call(&rewrite_projections(sig.chars().collect::<Vec<_>>().as_slice()), args);
    }
    let close = match matching_angle(&chars, 0) {
        Some(c) if c + 1 == chars.len() => c,
        _ => return format!("{sig}::Apply<{args}>"),
    };
    let inner = &chars[1..close];
    let Some(as_idx) = find_top_level_as(inner) else {
        return format!("{sig}::Apply<{args}>");
    };
    let f_str = rewrite_projections(&inner[..as_idx]);
    let trait_chars: Vec<char> = inner[as_idx + 4..].to_vec();
    let targs = split_trait_path(&trait_chars, "AsTrait")
        .map(|(_, t)| rewrite_projections(t))
        .unwrap_or_default();
    let mut parts: Vec<String> = Vec::new();
    if !targs.is_empty() {
        parts.push(targs);
    }
    parts.push(f_str);
    if !args.is_empty() {
        parts.push(args.to_string());
    }
    format!("{sig}::Apply<{}>", parts.join(", "))
}

/// Recover the attached index name from a `<... as ...::HasElim<...>>::Name`
/// projection when `after` starts with `::<ident>`.
fn has_elim_index(chars: &[char], after: &[char]) -> Option<usize> {
    if after.len() < 3 || after[0] != ':' || after[1] != ':' {
        return None;
    }
    let mut end = 2;
    while end < after.len() && (after[end].is_alphanumeric() || after[end] == '_') {
        end += 1;
    }
    if end == 2 {
        return None;
    }
    find_top_level(chars, "::HasElim<")?;
    Some(end)
}

/// The suffix length consumed by an identifier following `::`.
fn assoc_ident_len(after: &[char]) -> Option<usize> {
    if after.len() < 3 || after[0] != ':' || after[1] != ':' {
        return None;
    }
    let mut end = 2;
    while end < after.len() && (after[end].is_alphanumeric() || after[end] == '_') {
        end += 1;
    }
    if end == 2 {
        return None;
    }
    Some(end)
}

/// Rewrite `CanCall` / `Domain` `::Out` projections and
/// `<V as Dom::HasElim<...>>::Idx` projections into their surface forms,
/// recursively.
fn rewrite_projections(chars: &[char]) -> String {
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '<' && !is_arrow(chars, i) {
            if let Some(close) = matching_angle(chars, i) {
                let inner = &chars[i + 1..close];
                let after = &chars[close + 1..];
                if let Some((replacement, consumed)) = rewrite_one_projection(inner, after) {
                    out.push_str(&replacement);
                    i = close + 1 + consumed;
                    continue;
                }
                out.push('<');
                out.push_str(&rewrite_projections(inner));
                out.push('>');
                i = close + 1;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// Rewrite a single projection `<inner>::assoc`, returning the rendered text
/// and the number of chars consumed after the closing `>`.
fn rewrite_one_projection(inner: &[char], after: &[char]) -> Option<(String, usize)> {
    let assoc_len = assoc_ident_len(after)?;
    let assoc: String = after[2..assoc_len].iter().collect();
    let as_idx = find_top_level_as(inner)?;
    let self_str: String = inner[..as_idx].iter().collect();
    let trait_str: Vec<char> = inner[as_idx + 4..].iter().copied().collect();

    if assoc == "Out" {
        if let Some((path, args)) = split_trait_path(&trait_str, "CanCall") {
            let base = rewrite_projections(path);
            let args = rewrite_projections(args);
            return Some((render_call(&base, &args), assoc_len));
        }
        if let Some((path, _)) = split_trait_path(&trait_str, "Domain") {
            let sig = rewrite_projections(path);
            let self_chars: Vec<char> = self_str.trim_end().chars().collect();
            if let Some((base, args)) = split_input_args(&self_chars) {
                let args = rewrite_projections(args);
                if base.first() == Some(&'<') {
                    let base_str: String = base.iter().collect();
                    return Some((
                        render_signature_apply(&sig, &base_str, &args),
                        assoc_len,
                    ));
                }
                let base = rewrite_projections(base);
                return Some((render_call(&base, &args), assoc_len));
            }
        }
        return None;
    }

    if has_elim_index(&trait_str, after).is_some() {
        let self_rendered = rewrite_projections(&self_str.chars().collect::<Vec<_>>());
        return Some((format!("{self_rendered}::{assoc}"), assoc_len));
    }

    None
}

/// Read the end index of a path starting at `start` (identifier chars and `::`).
fn read_path_end(chars: &[char], start: usize) -> usize {
    let mut end = start;
    while end < chars.len() && (chars[end].is_alphanumeric() || chars[end] == '_' || chars[end] == ':') {
        end += 1;
    }
    end
}

/// Parse a closed Peano chain rooted at `start` with the given module `prefix`,
/// returning `(depth, end_index)`.
fn parse_peano(chars: &[char], start: usize, prefix: &[char]) -> Option<(usize, usize)> {
    if prefix.is_empty() || start + prefix.len() > chars.len() {
        return None;
    }
    if !chars[start..start + prefix.len()].eq(prefix) {
        return None;
    }
    let i = start + prefix.len();
    if chars[i..].starts_with(&[':', ':', 'Z', 'e', 'r', 'o']) {
        return Some((0, i + 6));
    }
    let succ: Vec<char> = "::Succ<".chars().collect();
    if chars[i..].starts_with(&succ) {
        let open = i + 6;
        let close = matching_angle(chars, open)?;
        let (depth, inner_end) = parse_peano(chars, open + 1, prefix)?;
        if inner_end != close {
            return None;
        }
        return Some((depth + 1, close + 1));
    }
    None
}

/// Fold closed Peano `Succ` chains into `Prefix::lit!(n)`.
fn fold_peano(chars: &[char]) -> String {
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_alphanumeric() || c == '_' {
            let path_end = read_path_end(chars, i);
            let path = &chars[i..path_end];
            let is_peano_ctor = path.ends_with(&[':', ':', 'S', 'u', 'c', 'c'])
                || path.ends_with(&[':', ':', 'Z', 'e', 'r', 'o']);
            if is_peano_ctor {
                let mut sep = None;
                let mut k = 0;
                while k + 1 < path.len() {
                    if path[k] == ':' && path[k + 1] == ':' {
                        sep = Some(k);
                    }
                    k += 1;
                }
                let Some(sep) = sep else {
                    out.push_str(&path.iter().collect::<String>());
                    i = path_end;
                    continue;
                };
                let prefix = &path[..sep];
                let prefix_str: String = prefix.iter().collect();
                if is_nat_prefix(&prefix_str) {
                    if let Some((depth, end)) = parse_peano(chars, i, prefix) {
                        if depth >= 1 {
                            out.push_str(&prefix_str);
                            out.push_str("::lit!(");
                            out.push_str(&depth.to_string());
                            out.push(')');
                            i = end;
                            continue;
                        }
                    }
                }
                out.push_str(&path.iter().collect::<String>());
                i = path_end;
                continue;
            }
            out.push_str(&path.iter().collect::<String>());
            i = path_end;
            continue;
        }
        out.push(c);
        i += 1;
    }
    out
}

/// Render a lowered Rust type/path string in clean surface DTT syntax.
///
/// This is the one string-level pretty printer shared by diagnostics, the
/// `compat` layer, the MCP server, and the LSP server.
pub fn pretty_dtt_string(raw: &str) -> String {
    let stripped = strip_abi_segments(raw);
    let chars: Vec<char> = stripped.chars().collect();
    let projected = rewrite_projections(&chars);
    let chars: Vec<char> = projected.chars().collect();
    fold_peano(&chars)
}

#[cfg(feature = "driver")]
mod driver {
    use rustc_hir::def_id::DefId;
    use rustc_middle::ty::{self, GenericArg, GenericArgKind, Ty, TyCtxt, TyKind};

    use crate::compat;

    use super::{
        is_fin_prefix, is_list_prefix, is_nat_prefix, is_vec_prefix, pretty_dtt_string,
    };

    /// Render a `DefId` path stripped of internal `::intro::` / `::formation::`
    /// / `::elim::` / `::conv::` segments.
    pub fn clean_def_path(tcx: TyCtxt<'_>, def_id: DefId) -> String {
        pretty_dtt_string(&tcx.def_path_str(def_id))
    }

    /// Render one generic argument list, lifetimes first, skipping erased
    /// anonymous lifetimes.
    fn render_args<'tcx>(tcx: TyCtxt<'tcx>, args: &[GenericArg<'tcx>]) -> Vec<String> {
        let mut lifetimes = Vec::new();
        let mut rest = Vec::new();
        for arg in args {
            match arg.kind() {
                GenericArgKind::Lifetime(lt) => {
                    if !lt.is_erased() {
                        lifetimes.push(lt.to_string());
                    }
                }
                GenericArgKind::Type(t) => rest.push(pretty_ty(tcx, t)),
                GenericArgKind::Const(c) => rest.push(c.to_string()),
            }
        }
        lifetimes.extend(rest);
        lifetimes
    }

    /// The path prefix of a constructor, e.g. `du_t3_corpus::Nat` for
    /// `du_t3_corpus::Nat::Succ`.
    fn ctor_prefix(name: &str) -> &str {
        name.rsplit_once("::").map(|(p, _)| p).unwrap_or("")
    }

    /// Fold a closed Peano chain rooted at `ty` whose module path is `prefix`.
    fn peano_depth<'tcx>(tcx: TyCtxt<'tcx>, ty: Ty<'tcx>, prefix: &str) -> Option<usize> {
        let TyKind::Adt(adt, args) = ty.kind() else {
            return None;
        };
        let full = clean_def_path(tcx, adt.did());
        if ctor_prefix(&full) != prefix {
            return None;
        }
        match tcx.item_name(adt.did()).as_str() {
            "Zero" => Some(0),
            "Succ" => {
                let inner = args.types().next()?;
                Some(peano_depth(tcx, inner, prefix)? + 1)
            }
            _ => None,
        }
    }

    /// Fold a closed Peano chain regardless of which crate defines `Nat`.
    fn peano_depth_nat<'tcx>(tcx: TyCtxt<'tcx>, ty: Ty<'tcx>) -> Option<usize> {
        let TyKind::Adt(adt, args) = ty.kind() else {
            return None;
        };
        let full = clean_def_path(tcx, adt.did());
        if !is_nat_prefix(ctor_prefix(&full)) {
            return None;
        }
        match tcx.item_name(adt.did()).as_str() {
            "Zero" => Some(0),
            "Succ" => {
                let inner = args.types().next()?;
                Some(peano_depth_nat(tcx, inner)? + 1)
            }
            _ => None,
        }
    }

    /// Fold a closed `Fin` index into `(index, bound)`.
    fn fin_value<'tcx>(tcx: TyCtxt<'tcx>, ty: Ty<'tcx>) -> Option<(usize, usize)> {
        let TyKind::Adt(adt, args) = ty.kind() else {
            return None;
        };
        let full = clean_def_path(tcx, adt.did());
        if !is_fin_prefix(ctor_prefix(&full)) {
            return None;
        }
        match tcx.item_name(adt.did()).as_str() {
            "FZero" => {
                let k = args.types().next()?;
                Some((0, peano_depth_nat(tcx, k)? + 1))
            }
            "FSucc" => {
                let inner = args.types().next()?;
                let (i, n) = fin_value(tcx, inner)?;
                Some((i + 1, n + 1))
            }
            _ => None,
        }
    }

    /// Collect a closed `List` chain, returning its element type and rendered
    /// elements.
    fn list_chain<'tcx>(tcx: TyCtxt<'tcx>, ty: Ty<'tcx>) -> Option<(Ty<'tcx>, Vec<String>)> {
        let TyKind::Adt(adt, args) = ty.kind() else {
            return None;
        };
        let full = clean_def_path(tcx, adt.did());
        if !is_list_prefix(ctor_prefix(&full)) {
            return None;
        }
        match tcx.item_name(adt.did()).as_str() {
            "Nil" => {
                let elem = args.types().next()?;
                Some((elem, Vec::new()))
            }
            "Cons" => {
                let mut types = args.types();
                let elem = types.next()?;
                let head = types.next()?;
                let tail = types.next()?;
                let (base, mut elems) = list_chain(tcx, tail)?;
                if base != elem {
                    return None;
                }
                elems.insert(0, pretty_ty(tcx, head));
                Some((elem, elems))
            }
            _ => None,
        }
    }

    /// Collect a closed `Vec` chain, returning its element type and rendered
    /// elements.
    fn vec_chain<'tcx>(tcx: TyCtxt<'tcx>, ty: Ty<'tcx>) -> Option<(Ty<'tcx>, Vec<String>)> {
        let TyKind::Adt(adt, args) = ty.kind() else {
            return None;
        };
        let full = clean_def_path(tcx, adt.did());
        if !is_vec_prefix(ctor_prefix(&full)) {
            return None;
        }
        match tcx.item_name(adt.did()).as_str() {
            "VNil" => {
                let elem = args.types().next()?;
                Some((elem, Vec::new()))
            }
            "VCons" => {
                let mut types = args.types();
                let elem = types.next()?;
                let head = types.next()?;
                let tail = types.next()?;
                let (base, mut elems) = vec_chain(tcx, tail)?;
                if base != elem {
                    return None;
                }
                elems.insert(0, pretty_ty(tcx, head));
                Some((elem, elems))
            }
            _ => None,
        }
    }

    /// Render a generic `Adt<...>` with lifetimes first.
    fn generic_adt<'tcx>(tcx: TyCtxt<'tcx>, path: &str, args: &[GenericArg<'tcx>]) -> String {
        let rendered = render_args(tcx, args);
        if rendered.is_empty() {
            path.to_string()
        } else {
            format!("{path}<{}>", rendered.join(", "))
        }
    }

    /// Count the non-lifetime type parameters declared by a signature
    /// module's `AsType`, i.e. the signature's type-level telescope prefix.
    fn signature_arg_count(tcx: TyCtxt<'_>, sig_mod: DefId) -> usize {
        let as_type = compat::find_child(tcx, sig_mod, "AsType")
            .map(|(id, _)| id)
            .or_else(|| {
                let formation = compat::find_child_mod(tcx, sig_mod, "formation")?;
                compat::find_child(tcx, formation, "AsType").map(|(id, _)| id)
            });
        let Some(as_type) = as_type else {
            return 0;
        };
        tcx.generics_of(as_type)
            .own_params
            .iter()
            .filter(|p| !matches!(p.kind, ty::GenericParamDefKind::Lifetime))
            .count()
    }

    /// Render a projection alias (`Call`, `Apply`, ATB index, or fallback).
    fn pretty_alias<'tcx>(tcx: TyCtxt<'tcx>, ty: Ty<'tcx>, alias: &ty::AliasTy<'tcx>) -> String {
        if let ty::AliasTyKind::Projection { def_id } = alias.kind {
            let assoc = tcx.item_name(def_id);
            let trait_id = tcx.parent(def_id);
            let trait_name = tcx.opt_item_name(trait_id).map(|s| s.as_str().to_string());

            if assoc.as_str() == "Out" && trait_name.as_deref() == Some("CanCall") {
                let fn_path = clean_def_path(tcx, tcx.parent(trait_id));
                let rendered = render_args(tcx, &alias.args.as_slice()[1..]);
                return if rendered.is_empty() {
                    format!("{fn_path}::Call")
                } else {
                    format!("{fn_path}::Call<{}>", rendered.join(", "))
                };
            }

            if assoc.as_str() == "Out" && trait_name.as_deref() == Some("Domain") {
                let self_ty = alias.self_ty();
                if let TyKind::Adt(self_adt, self_args) = self_ty.kind() {
                    if tcx.item_name(self_adt.did()).as_str() == "InputArgs" {
                        let fn_path = clean_def_path(tcx, tcx.parent(self_adt.did()));
                        let rendered = render_args(tcx, self_args.as_slice());
                        return if rendered.is_empty() {
                            format!("{fn_path}::Call")
                        } else {
                            format!("{fn_path}::Call<{}>", rendered.join(", "))
                        };
                    }
                }
                if let TyKind::Alias(_, inner) = self_ty.kind() {
                    if let ty::AliasTyKind::Projection { def_id: input_assoc } = inner.kind {
                        if tcx.item_name(input_assoc).as_str() == "InputArgs" {
                            let as_trait = tcx.parent(input_assoc);
                            let sig_mod = tcx.parent(as_trait);
                            let sig_path = clean_def_path(tcx, sig_mod);
                            let targ_count = signature_arg_count(tcx, sig_mod);
                            let mut lifetimes = Vec::new();
                            let mut type_args = Vec::new();
                            let mut term_args = Vec::new();
                            for (index, arg) in inner.args.iter().enumerate() {
                                if index == 0 {
                                    continue;
                                }
                                match arg.kind() {
                                    GenericArgKind::Lifetime(lt) => {
                                        if !lt.is_erased() {
                                            lifetimes.push(lt.to_string());
                                        }
                                    }
                                    GenericArgKind::Type(t) => {
                                        if index <= targ_count {
                                            type_args.push(pretty_ty(tcx, t));
                                        } else {
                                            term_args.push(pretty_ty(tcx, t));
                                        }
                                    }
                                    GenericArgKind::Const(c) => term_args.push(c.to_string()),
                                }
                            }
                            type_args.push(pretty_ty(tcx, inner.self_ty()));
                            lifetimes.extend(type_args);
                            lifetimes.extend(term_args);
                            return format!("{sig_path}::Apply<{}>", lifetimes.join(", "));
                        }
                    }
                }
            }

            if trait_name.as_deref() == Some("HasElim") {
                return format!("{}::{}", pretty_ty(tcx, alias.self_ty()), assoc);
            }
        }
        pretty_dtt_string(&ty.to_string())
    }

    /// Render one `Ty<'tcx>` in clean surface DTT syntax.
    pub fn pretty_ty<'tcx>(tcx: TyCtxt<'tcx>, ty: Ty<'tcx>) -> String {
        match ty.kind() {
            TyKind::Adt(adt, args) => {
                let did = adt.did();
                let name = tcx.item_name(did);
                let full = clean_def_path(tcx, did);
                let prefix = ctor_prefix(&full).to_string();
                match name.as_str() {
                    "Zero" if is_nat_prefix(&prefix) => format!("{prefix}::Zero"),
                    "Succ" if is_nat_prefix(&prefix) => {
                        let Some(inner) = args.types().next() else {
                            return generic_adt(tcx, &full, args);
                        };
                        match peano_depth(tcx, ty, &prefix) {
                            Some(depth) => format!("{prefix}::lit!({depth})"),
                            None => format!("{prefix}::Succ<{}>", pretty_ty(tcx, inner)),
                        }
                    }
                    "FZero" | "FSucc" if is_fin_prefix(&prefix) => match fin_value(tcx, ty) {
                        Some((index, bound)) => format!("{prefix}::lit!({index} below {bound})"),
                        None => generic_adt(tcx, &full, args),
                    },
                    "Nil" if is_list_prefix(&prefix) => match args.types().next() {
                        Some(elem) => format!("{prefix}::Nil<{}>", pretty_ty(tcx, elem)),
                        None => generic_adt(tcx, &full, args),
                    },
                    "Cons" if is_list_prefix(&prefix) => match list_chain(tcx, ty) {
                        Some((elem, elems)) if !elems.is_empty() => format!(
                            "{prefix}::lit![{}; {}]",
                            pretty_ty(tcx, elem),
                            elems.join(", ")
                        ),
                        _ => generic_adt(tcx, &full, args),
                    },
                    "VNil" if is_vec_prefix(&prefix) => match args.types().next() {
                        Some(elem) => format!("{prefix}::VNil<{}>", pretty_ty(tcx, elem)),
                        None => generic_adt(tcx, &full, args),
                    },
                    "VCons" if is_vec_prefix(&prefix) => match vec_chain(tcx, ty) {
                        Some((elem, elems)) if !elems.is_empty() => format!(
                            "{prefix}::lit![{}; {}]",
                            pretty_ty(tcx, elem),
                            elems.join(", ")
                        ),
                        _ => generic_adt(tcx, &full, args),
                    },
                    _ => generic_adt(tcx, &full, args),
                }
            }
            TyKind::Alias(_, alias) => pretty_alias(tcx, ty, alias),
            TyKind::Param(p) => p.name.as_str().to_string(),
            _ => pretty_dtt_string(&ty.to_string()),
        }
    }

    /// Render a `TraitRef<'tcx>` as `Path<Args...>`, excluding `Self` and
    /// preserving leading lifetimes.
    pub fn pretty_trait_ref<'tcx>(tcx: TyCtxt<'tcx>, tr: ty::TraitRef<'tcx>) -> String {
        let path = clean_def_path(tcx, tr.def_id);
        let args = render_args(tcx, &tr.args.as_slice()[1..]);
        if args.is_empty() {
            path
        } else {
            format!("{path}<{}>", args.join(", "))
        }
    }
}

#[cfg(feature = "driver")]
pub use driver::{clean_def_path, pretty_trait_ref, pretty_ty};

#[cfg(test)]
mod tests {
    use super::pretty_dtt_string;

    #[test]
    fn folds_closed_peano_chains() {
        assert_eq!(
            pretty_dtt_string(
                "du_t3_corpus::Nat::Succ<du_t3_corpus::Nat::Succ<du_t3_corpus::Nat::Zero>>"
            ),
            "du_t3_corpus::Nat::lit!(2)"
        );
        assert_eq!(
            pretty_dtt_string("du_t3_corpus::Nat::Succ<du_t3_corpus::Nat::Zero>"),
            "du_t3_corpus::Nat::lit!(1)"
        );
    }

    #[test]
    fn folds_prefixed_and_unprefixed_peano_chains() {
        assert_eq!(
            pretty_dtt_string("du_t3_corpus::TNat::Succ<du_t3_corpus::TNat::Zero>"),
            "du_t3_corpus::TNat::lit!(1)"
        );
        assert_eq!(
            pretty_dtt_string("du_t3_corpus::Nat::Succ<du_t3_corpus::Nat::Zero>"),
            "du_t3_corpus::Nat::lit!(1)"
        );
        assert_eq!(
            pretty_dtt_string("TNat::Succ<TNat::Succ<TNat::Zero>>"),
            "TNat::lit!(2)"
        );
    }

    #[test]
    fn leaves_symbolic_and_zero_chains_alone() {
        assert_eq!(
            pretty_dtt_string("du_t3_corpus::Nat::Zero"),
            "du_t3_corpus::Nat::Zero"
        );
        assert_eq!(
            pretty_dtt_string("du_t3_corpus::Nat::Succ<K>"),
            "du_t3_corpus::Nat::Succ<K>"
        );
        assert_eq!(
            pretty_dtt_string(
                "du_t3_corpus::Nat::Succ<du_t3_corpus::Nat::Succ<K>>"
            ),
            "du_t3_corpus::Nat::Succ<du_t3_corpus::Nat::Succ<K>>"
        );
    }

    #[test]
    fn strips_abi_segments() {
        assert_eq!(
            pretty_dtt_string(
                "du_t3_corpus::Nat::intro::Succ<du_t3_corpus::Nat::formation::AsType>"
            ),
            "du_t3_corpus::Nat::Succ<du_t3_corpus::Nat::AsType>"
        );
        assert_eq!(
            pretty_dtt_string("du_t3_corpus::elim::HasElim<du_t3_corpus::conv::N>"),
            "du_t3_corpus::HasElim<du_t3_corpus::N>"
        );
    }

    #[test]
    fn rewrites_can_call_projections_to_calls() {
        assert_eq!(
            pretty_dtt_string("<() as du_t3_corpus::Double::CanCall<N>>::Out"),
            "du_t3_corpus::Double::Call<N>"
        );
        assert_eq!(
            pretty_dtt_string(
                "<() as du_t3_corpus::Nat::Add::CanCall<N, M>>::Out"
            ),
            "du_t3_corpus::Nat::Add::Call<N, M>"
        );
    }

    #[test]
    fn rewrites_domain_projections_to_calls() {
        assert_eq!(
            pretty_dtt_string(
                "<du_t3_corpus::Double::InputArgs<N> as du_t3_corpus::Double::Domain>::Out"
            ),
            "du_t3_corpus::Double::Call<N>"
        );
        assert_eq!(
            pretty_dtt_string(
                "<du_t3_corpus::Nat::Add::InputArgs<N, M> as du_t3_corpus::Nat::Add::Domain>::Out"
            ),
            "du_t3_corpus::Nat::Add::Call<N, M>"
        );
    }

    #[test]
    fn rewrites_signature_domain_projections_to_apply() {
        assert_eq!(
            pretty_dtt_string(
                "<<F as du_t3_corpus::ListBinOp::AsTrait<T>>::InputArgs<L1, L2> as du_t3_corpus::ListBinOp::Domain>::Out"
            ),
            "du_t3_corpus::ListBinOp::Apply<T, F, L1, L2>"
        );
    }

    #[test]
    fn rewrites_nested_calls() {
        assert_eq!(
            pretty_dtt_string(
                "<() as du_t3_corpus::Outer::CanCall<<() as du_t3_corpus::Inner::CanCall<N>>::Out>>::Out"
            ),
            "du_t3_corpus::Outer::Call<du_t3_corpus::Inner::Call<N>>"
        );
    }

    #[test]
    fn rewrites_zero_arg_calls_without_empty_angles() {
        assert_eq!(
            pretty_dtt_string("<() as du_t3_corpus::Nullary::CanCall>::Out"),
            "du_t3_corpus::Nullary::Call"
        );
        assert_eq!(
            pretty_dtt_string(
                "<du_t3_corpus::Nullary::InputArgs as du_t3_corpus::Nullary::Domain>::Out"
            ),
            "du_t3_corpus::Nullary::Call"
        );
    }

    #[test]
    fn rewrites_has_elim_index_projections() {
        assert_eq!(
            pretty_dtt_string("<V as du_t3_corpus::Vec::HasElim<Nat::AsType>>::N"),
            "V::N"
        );
        assert_eq!(
            pretty_dtt_string(
                "<<du_t3_corpus::Vec::intro::VNil<Nat::AsType> as du_t3_corpus::Vec::HasElim<Nat::AsType>>::N>"
            ),
            "<du_t3_corpus::Vec::VNil<Nat::AsType>::N>"
        );
    }

    #[test]
    fn leaves_unrelated_projections_alone() {
        assert_eq!(
            pretty_dtt_string("<T as core::ops::Fn<A>>::Output"),
            "<T as core::ops::Fn<A>>::Output"
        );
    }

    #[test]
    fn handles_arrows_without_misparsing() {
        assert_eq!(
            pretty_dtt_string("fn(du_t3_corpus::Nat::Zero) -> du_t3_corpus::Nat::Zero"),
            "fn(du_t3_corpus::Nat::Zero) -> du_t3_corpus::Nat::Zero"
        );
        assert_eq!(
            pretty_dtt_string(
                "<() as du_t3_corpus::FnPtr::CanCall<fn() -> du_t3_corpus::Nat::Zero>>::Out"
            ),
            "du_t3_corpus::FnPtr::Call<fn() -> du_t3_corpus::Nat::Zero>"
        );
    }

    #[test]
    fn folds_only_nat_prefixes() {
        assert_eq!(
            pretty_dtt_string("du_t3_corpus::Nat::Succ<du_t3_corpus::Nat::Zero>"),
            "du_t3_corpus::Nat::lit!(1)"
        );
        assert_eq!(
            pretty_dtt_string("other::Zero::Succ<other::Zero::Zero>"),
            "other::Zero::Succ<other::Zero::Zero>"
        );
        assert_eq!(
            pretty_dtt_string("other::Succ<other::Zero>"),
            "other::Succ<other::Zero>"
        );
    }
}
