//! Phase 2A, Check 5 — Structural termination via Lee–Jones–Ben-Amram
//! Size-Change Termination (SCT) over the unified call graph of local `zfn`,
//! `_match_k`, `_block_k`, and `_struct_k` modules.

use std::collections::{HashMap, HashSet, VecDeque};

use rustc_hir::def_id::{DefId, LocalDefId};
use rustc_middle::ty::{self, GenericArg, Ty, TyCtxt, TyKind};
use rustc_span::Span;

use crate::compat;
use crate::diag::{self, DiagKind, DiagSink, DttDiagnostic};
use crate::program::{ExprKind, MatchDef, ModuleRef, Program, ZfnBody, ZfnDef};

/// Size-change ordering between a caller parameter slot and a callee argument
/// slot.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Rel {
    /// No known size-change bound (`?`).
    None = 0,
    /// Non-increasing (`=`, exact same parameter passed through).
    Eq = 1,
    /// Strictly decreasing (`<`, strict subterm bound inside a constructor
    /// pattern).
    Lt = 2,
}

impl Rel {
    fn join(self, other: Self) -> Self {
        if self >= other { self } else { other }
    }

    fn compose(self, other: Self) -> Self {
        match (self, other) {
            (Rel::None, _) | (_, Rel::None) => Rel::None,
            (Rel::Lt, _) | (_, Rel::Lt) => Rel::Lt,
            (Rel::Eq, Rel::Eq) => Rel::Eq,
        }
    }
}

/// An `m × n` size-change matrix (`rows` = caller slots, `cols` = callee slots).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Matrix {
    rows: usize,
    cols: usize,
    cells: Vec<Rel>,
}

impl Matrix {
    fn empty(rows: usize, cols: usize) -> Self {
        Self {
            rows,
            cols,
            cells: vec![Rel::None; rows * cols],
        }
    }

    fn get(&self, r: usize, c: usize) -> Rel {
        self.cells[r * self.cols + c]
    }

    fn set_join(&mut self, r: usize, c: usize, rel: Rel) {
        let idx = r * self.cols + c;
        self.cells[idx] = self.cells[idx].join(rel);
    }

    fn compose(&self, rhs: &Self) -> Self {
        debug_assert_eq!(self.cols, rhs.rows);
        let mut out = Self::empty(self.rows, rhs.cols);
        for i in 0..self.rows {
            for k in 0..self.cols {
                let a = self.get(i, k);
                if a == Rel::None {
                    continue;
                }
                for j in 0..rhs.cols {
                    let b = rhs.get(k, j);
                    if b != Rel::None {
                        out.set_join(i, j, a.compose(b));
                    }
                }
            }
        }
        out
    }

    fn is_idempotent(&self) -> bool {
        self.rows == self.cols && self.compose(self) == *self
    }

    fn has_strict_diagonal(&self) -> bool {
        (0..self.rows.min(self.cols)).any(|i| self.get(i, i) == Rel::Lt)
    }
}

/// A size-change graph edge `(from, to, matrix)`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct EdgeKey {
    from: DefId,
    to: DefId,
    mat: Matrix,
}

/// Collect parameter indices of `def_id` whose declared bound is `du_t3::Type`.
fn type_param_indices(tcx: TyCtxt<'_>, type_trait: DefId, def_id: DefId) -> HashSet<u32> {
    let mut out = HashSet::new();
    for (clause, _) in compat::predicates_of(tcx, def_id) {
        if let ty::ClauseKind::Trait(tp) = clause.kind().skip_binder() {
            if tp.def_id() == type_trait {
                if let TyKind::Param(p) = tp.self_ty().kind() {
                    out.insert(p.index);
                }
            }
        }
    }
    out
}

/// Map each generic parameter index of `impl_def_id` to `(caller_slot, Rel)`.
fn map_caller_params<'tcx>(
    tcx: TyCtxt<'tcx>,
    type_trait: DefId,
    impl_def_id: LocalDefId,
    caller_args: &[GenericArg<'tcx>],
) -> HashMap<u32, Vec<(usize, Rel)>> {
    let type_params = type_param_indices(tcx, type_trait, impl_def_id.to_def_id());
    let mut map: HashMap<u32, Vec<(usize, Rel)>> = HashMap::new();

    for (slot, arg) in caller_args.iter().enumerate() {
        let Some(ty) = arg.as_type() else {
            continue;
        };
        collect_param_rels(ty, slot, false, &type_params, &mut map);
    }
    map
}

/// Walk a pattern type recursively: top-level `Param(p)` gives `(slot, Eq)`;
/// a non-`Type` `Param(p)` nested inside a constructor `Adt` gives `(slot, Lt)`.
fn collect_param_rels<'tcx>(
    ty: Ty<'tcx>,
    slot: usize,
    strictly_inside_ctor: bool,
    type_params: &HashSet<u32>,
    out: &mut HashMap<u32, Vec<(usize, Rel)>>,
) {
    match ty.kind() {
        TyKind::Param(p) => {
            if type_params.contains(&p.index) {
                if !strictly_inside_ctor {
                    out.entry(p.index).or_default().push((slot, Rel::Eq));
                }
            } else {
                let rel = if strictly_inside_ctor {
                    Rel::Lt
                } else {
                    Rel::Eq
                };
                out.entry(p.index).or_default().push((slot, rel));
            }
        }
        TyKind::Adt(_, args) => {
            for a in args.types() {
                collect_param_rels(a, slot, true, type_params, out);
            }
        }
        _ => {}
    }
}

/// Whether `ty` mentions any named typed hole (`ExprKind::Hole`) anywhere in
/// its type tree (used to suppress bogus `NonTermination` errors on incomplete
/// recursive calls containing `?name`).
fn ty_mentions_hole<'tcx>(prog: &Program<'tcx>, ty: Ty<'tcx>) -> bool {
    match ty.kind() {
        TyKind::Adt(adt, args) => {
            if matches!(
                prog.exprs.get(&adt.did()).map(|e| &e.kind),
                Some(crate::program::ExprKind::Hole(_))
            ) {
                return true;
            }
            args.types().any(|t| ty_mentions_hole(prog, t))
        }
        TyKind::Alias(_, alias) => alias.args.types().any(|t| ty_mentions_hole(prog, t)),
        TyKind::Tuple(tys) => tys.iter().any(|t| ty_mentions_hole(prog, t)),
        _ => false,
    }
}

/// Extract all outgoing size-change edges from `impl_def_id`'s `where`-clauses
/// to known local call-graph nodes.
fn extract_edges<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    from_node: DefId,
    impl_def_id: LocalDefId,
    caller_args: &[GenericArg<'tcx>],
    node_arity: &HashMap<DefId, usize>,
    match_nodes: &HashSet<DefId>,
) -> Vec<EdgeKey> {
    let caller_rows = caller_args.len();
    let param_rels = map_caller_params(tcx, prog.kernel.type_trait, impl_def_id, caller_args);
    let mut edges = Vec::new();

    for (clause, _) in compat::explicit_predicates_of(tcx, impl_def_id.to_def_id()) {
        let ty::ClauseKind::Trait(tp) = clause.kind().skip_binder() else {
            continue;
        };
        let tr_did = tp.def_id();

        let target: Option<(DefId, Vec<GenericArg<'tcx>>)> =
            if let Some(&owner) = prog.can_call_to_owner.get(&tr_did) {
                let owner_mod = owner.mod_id();
                if node_arity.contains_key(&owner_mod) && tp.trait_ref.args.len() > 1 {
                    Some((
                        owner_mod,
                        compat::term_args(&tp.trait_ref.args.as_slice()[1..]).to_vec(),
                    ))
                } else {
                    None
                }
            } else if let Some(&bid) = prog.compute_block_to_block.get(&tr_did) {
                if node_arity.contains_key(&bid.0) {
                    match tp.self_ty().kind() {
                        TyKind::Adt(_, args) => {
                            Some((bid.0, compat::term_args(args.as_slice()).to_vec()))
                        }
                        _ => None,
                    }
                } else {
                    None
                }
            } else if prog.iface_to_domain.contains_key(&tr_did) {
                if let TyKind::Adt(carrier_adt, args) = tp.self_ty().kind() {
                    if matches!(
                        prog.exprs.get(&carrier_adt.did()).map(|e| &e.kind),
                        Some(ExprKind::StructCarrier(_))
                    ) {
                        let struct_mod = tcx.parent(carrier_adt.did());
                        if node_arity.contains_key(&struct_mod) {
                            Some((struct_mod, compat::term_args(args.as_slice()).to_vec()))
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                } else {
                    None
                }
            } else if tr_did == prog.kernel.eval_trait
                || prog
                    .arm_check_to_match
                    .get(&tr_did)
                    .is_some_and(|mid| match_nodes.contains(&mid.0))
            {
                match_elim_edge_target(prog, tp.self_ty(), match_nodes)
            } else {
                None
            };

        let Some((to_node, callee_args)) = target else {
            continue;
        };
        let Some(&callee_cols) = node_arity.get(&to_node) else {
            continue;
        };
        if callee_args.len() != callee_cols {
            continue;
        }
        if callee_args
            .iter()
            .filter_map(|a| a.as_type())
            .any(|ty| ty_mentions_hole(prog, ty))
        {
            continue;
        }

        let mut mat = Matrix::empty(caller_rows, callee_cols);
        for (col, arg) in callee_args.iter().enumerate() {
            let Some(ty) = arg.as_type() else {
                continue;
            };
            if let TyKind::Param(p) = ty.kind() {
                if let Some(rels) = param_rels.get(&p.index) {
                    for &(row, rel) in rels {
                        if row < caller_rows {
                            mat.set_join(row, col, rel);
                        }
                    }
                }
            }
        }

        edges.push(EdgeKey {
            from: from_node,
            to: to_node,
            mat,
        });
    }

    edges
}

/// Reconstruct a call-graph edge target `(_match_k, callee_args)` from an
/// eliminator projection `<Scrut as Dom::HasElim<...>>::Elim<_match_k::Matcher<Caps...>>`
/// strictly by `Program` `DefId` lookup.
fn match_elim_edge_target<'tcx>(
    prog: &Program<'tcx>,
    self_ty: Ty<'tcx>,
    match_nodes: &HashSet<DefId>,
) -> Option<(DefId, Vec<GenericArg<'tcx>>)> {
    let TyKind::Alias(_, alias) = self_ty.kind() else {
        return None;
    };
    let ty::AliasTyKind::Projection { def_id: elim_assoc } = alias.kind else {
        return None;
    };
    if !prog.elim_assoc_to_domain.contains_key(&elim_assoc) {
        return None;
    }
    let matcher_ty = alias.args.types().last()?;
    let TyKind::Adt(matcher_adt, matcher_args) = matcher_ty.kind() else {
        return None;
    };
    let &mid = prog.matcher_struct_to_match.get(&matcher_adt.did())?;
    let match_mod = mid.0;
    if !match_nodes.contains(&match_mod) {
        return None;
    }
    let m = prog.matches.get(&mid)?;
    let scrut_slot = m.scrut.slot();
    let mut args = compat::term_args(matcher_args.as_slice()).to_vec();
    if scrut_slot > args.len() {
        return None;
    }
    args.insert(scrut_slot, GenericArg::from(alias.self_ty()));
    Some((match_mod, args))
}

/// Non-lifetime parameter arity of a standalone `zfn`.
fn zfn_arity(tcx: TyCtxt<'_>, zfn: &ZfnDef) -> Option<usize> {
    let def_id = zfn.call_alias.or(zfn.app_struct)?;
    Some(
        tcx.generics_of(def_id)
            .own_params
            .iter()
            .filter(|p| !matches!(p.kind, ty::GenericParamDefKind::Lifetime))
            .count(),
    )
}

/// Non-lifetime telescope arity of a `_match_k` module (from `_match_k::Input`).
fn match_arity(tcx: TyCtxt<'_>, m: &MatchDef<'_>) -> Option<usize> {
    let input = m.input_trait?;
    Some(
        compat::assoc_items(tcx, input)
            .into_iter()
            .filter(|(_, _, kind)| matches!(kind, ty::AssocKind::Type { .. }))
            .count(),
    )
}

/// Identity generic arguments of an impl, one per non-lifetime parameter.
fn identity_args<'tcx>(tcx: TyCtxt<'tcx>, impl_def_id: LocalDefId) -> Vec<GenericArg<'tcx>> {
    tcx.generics_of(impl_def_id)
        .own_params
        .iter()
        .filter(|p| !matches!(p.kind, ty::GenericParamDefKind::Lifetime))
        .map(|p| GenericArg::from(Ty::new_param(tcx, p.index, p.name)))
        .collect()
}

/// The match telescope slot types of one arm, in `Input` declaration order.
fn arm_slot_args<'tcx>(tcx: TyCtxt<'tcx>, input_impl: LocalDefId) -> Vec<GenericArg<'tcx>> {
    let impl_did = input_impl.to_def_id();
    let tr = compat::impl_trait_ref(tcx, impl_did);
    let mut out = Vec::new();
    for (name, _, kind) in compat::assoc_items(tcx, tr.def_id) {
        if !matches!(kind, ty::AssocKind::Type { .. }) {
            continue;
        }
        if let Some((_, ty, _)) = compat::impl_assoc_type(tcx, impl_did, name.as_str()) {
            out.push(GenericArg::from(ty));
        }
    }
    out
}

/// Verify structural termination of all local DTT clause-functions and helper
/// modules via Size-Change Termination.
pub fn check<'tcx>(tcx: TyCtxt<'tcx>, prog: &Program<'tcx>, sink: &DiagSink) {
    let mut node_arity: HashMap<DefId, usize> = HashMap::new();
    let mut node_span: HashMap<DefId, Span> = HashMap::new();
    let mut node_order: Vec<DefId> = Vec::new();
    let mut direct_edges: Vec<(DefId, DefId)> = Vec::new();
    let mut match_nodes: HashSet<DefId> = HashSet::new();

    for &zid in &prog.local_zfns {
        let Some(zfn) = prog.zfns.get(&zid) else {
            continue;
        };
        if let Some(arity) = zfn_arity(tcx, zfn) {
            node_arity.insert(zid.0, arity);
            node_span.insert(zid.0, zfn.span);
            node_order.push(zid.0);
        }
    }
    for &mid in &prog.local_matches {
        let Some(m) = prog.matches.get(&mid) else {
            continue;
        };
        match_nodes.insert(mid.0);
        if let Some(arity) = match_arity(tcx, m) {
            node_arity.insert(mid.0, arity);
            node_span.insert(mid.0, m.span);
            node_order.push(mid.0);
        }
    }
    for &bid in &prog.local_blocks {
        let Some(blk) = prog.blocks.get(&bid) else {
            continue;
        };
        node_arity.insert(bid.0, blk.carrier_args.len());
        node_span.insert(bid.0, blk.span);
        node_order.push(bid.0);
    }
    for &sid in &prog.local_struct_lits {
        let Some(sl) = prog.struct_lits.get(&sid) else {
            continue;
        };
        node_arity.insert(sid.0, sl.carrier_args.len());
        node_span.insert(sid.0, sl.span);
        node_order.push(sid.0);
    }

    let mut seen: HashSet<EdgeKey> = HashSet::new();
    let mut queue: VecDeque<EdgeKey> = VecDeque::new();
    let mut by_from: HashMap<DefId, Vec<EdgeKey>> = HashMap::new();
    let mut by_to: HashMap<DefId, Vec<EdgeKey>> = HashMap::new();

    let push_edge = |edge: EdgeKey,
                     seen: &mut HashSet<EdgeKey>,
                     queue: &mut VecDeque<EdgeKey>,
                     by_from: &mut HashMap<DefId, Vec<EdgeKey>>,
                     by_to: &mut HashMap<DefId, Vec<EdgeKey>>| {
        if seen.insert(edge.clone()) {
            by_from.entry(edge.from).or_default().push(edge.clone());
            by_to.entry(edge.to).or_default().push(edge.clone());
            queue.push_back(edge);
        }
    };

    for &zid in &prog.local_zfns {
        let Some(zfn) = prog.zfns.get(&zid) else {
            continue;
        };
        let eval_impl = match zfn.body {
            ZfnBody::Direct { eval_impl, .. } | ZfnBody::Match { eval_impl, .. } => eval_impl,
        };
        if let Some(im) = eval_impl {
            let args = identity_args(tcx, im);
            for e in extract_edges(tcx, prog, zid.0, im, &args, &node_arity, &match_nodes) {
                direct_edges.push((e.from, e.to));
                push_edge(e, &mut seen, &mut queue, &mut by_from, &mut by_to);
            }
        }
    }
    for &mid in &prog.local_matches {
        let Some(m) = prog.matches.get(&mid) else {
            continue;
        };
        for arm in &m.arms {
            if let Some(im) = arm.eval_impl {
                let args = arm_slot_args(tcx, arm.input_impl);
                for e in extract_edges(tcx, prog, mid.0, im, &args, &node_arity, &match_nodes) {
                    direct_edges.push((e.from, e.to));
                    push_edge(e, &mut seen, &mut queue, &mut by_from, &mut by_to);
                }
            }
        }
    }
    for &bid in &prog.local_blocks {
        let Some(blk) = prog.blocks.get(&bid) else {
            continue;
        };
        for e in extract_edges(
            tcx,
            prog,
            bid.0,
            blk.impl_def_id,
            blk.carrier_args,
            &node_arity,
            &match_nodes,
        ) {
            direct_edges.push((e.from, e.to));
            push_edge(e, &mut seen, &mut queue, &mut by_from, &mut by_to);
        }
    }
    for &sid in &prog.local_struct_lits {
        let Some(sl) = prog.struct_lits.get(&sid) else {
            continue;
        };
        for e in extract_edges(
            tcx,
            prog,
            sid.0,
            sl.impl_def_id,
            sl.carrier_args,
            &node_arity,
            &match_nodes,
        ) {
            direct_edges.push((e.from, e.to));
            push_edge(e, &mut seen, &mut queue, &mut by_from, &mut by_to);
        }
    }

    const MAX_CLOSURE_EDGES: usize = 4096;
    while let Some(e) = queue.pop_front() {
        if seen.len() >= MAX_CLOSURE_EDGES {
            break;
        }
        let nexts = by_from.get(&e.to).cloned().unwrap_or_default();
        for f in nexts {
            let composed = EdgeKey {
                from: e.from,
                to: f.to,
                mat: e.mat.compose(&f.mat),
            };
            push_edge(composed, &mut seen, &mut queue, &mut by_from, &mut by_to);
        }
        let prevs = by_to.get(&e.from).cloned().unwrap_or_default();
        for p in prevs {
            let composed = EdgeKey {
                from: p.from,
                to: e.to,
                mat: p.mat.compose(&e.mat),
            };
            push_edge(composed, &mut seen, &mut queue, &mut by_from, &mut by_to);
        }
    }

    let mut bad_nodes: HashSet<DefId> = HashSet::new();
    for edge in &seen {
        if edge.from == edge.to && edge.mat.is_idempotent() && !edge.mat.has_strict_diagonal() {
            bad_nodes.insert(edge.from);
        }
    }

    let mut reported_roots: HashSet<DefId> = HashSet::new();
    for node in node_order {
        if !bad_nodes.contains(&node) {
            continue;
        }
        let root = top_level_owner(prog, node);
        if !reported_roots.insert(root) {
            continue;
        }
        let span = node_span
            .get(&root)
            .or_else(|| node_span.get(&node))
            .copied()
            .unwrap_or_else(|| tcx.def_span(root));
        let fn_name = compat::clean_def_path(tcx, root);
        let cycle = shortest_cycle(tcx, prog, root, &direct_edges);
        let cycle_note = format!("cycle: {cycle}");
        let message = format!(
            "[dtt] potential non-termination in `{fn_name}`: recursive call cycle has no strictly decreasing structural parameter"
        );
        let help = "ensure every recursive call passes a strictly smaller pattern-bound subterm along some parameter";
        let mut err = tcx.dcx().struct_span_err(span, message.clone());
        err.help(help);
        err.note(cycle_note.clone());
        err.emit();
        sink.push(
            DttDiagnostic::error(DiagKind::NonTermination, message)
                .with_span(diag::span_info(tcx.sess.source_map(), span))
                .with_found(cycle)
                .with_help(help)
                .with_notes(vec![cycle_note]),
        );
    }
}

/// Find a shortest cycle starting and ending at `root` over the direct call
/// graph, lifting internal `_match_k` / `_block_k` / `_struct_k` nodes to their
/// enclosing user function.
fn shortest_cycle<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    root: DefId,
    direct_edges: &[(DefId, DefId)],
) -> String {
    let mut adj: HashMap<DefId, Vec<DefId>> = HashMap::new();
    for &(from, to) in direct_edges {
        let a = top_level_owner(prog, from);
        let b = top_level_owner(prog, to);
        if a == b {
            continue;
        }
        adj.entry(a).or_default().push(b);
    }
    for neighbors in adj.values_mut() {
        let mut seen_neighbors: HashSet<DefId> = HashSet::new();
        neighbors.retain(|neighbor| seen_neighbors.insert(*neighbor));
    }

    let mut best: Option<Vec<DefId>> = None;
    if let Some(successors) = adj.get(&root) {
        for &start in successors {
            let mut visited: HashSet<DefId> = HashSet::new();
            let mut prev: HashMap<DefId, DefId> = HashMap::new();
            let mut queue: VecDeque<DefId> = VecDeque::new();
            visited.insert(start);
            queue.push_back(start);
            let mut found = false;
            while let Some(current) = queue.pop_front() {
                if current == root {
                    found = true;
                    break;
                }
                if let Some(nexts) = adj.get(&current) {
                    for &next in nexts {
                        if visited.insert(next) {
                            prev.insert(next, current);
                            queue.push_back(next);
                        }
                    }
                }
            }
            if !found {
                continue;
            }
            let mut reversed = Vec::new();
            let mut current = root;
            let mut reached = true;
            while current != start {
                let Some(&previous) = prev.get(&current) else {
                    reached = false;
                    break;
                };
                reversed.push(previous);
                current = previous;
            }
            if !reached {
                continue;
            }
            reversed.reverse();
            let mut full = vec![root];
            full.extend(reversed);
            full.push(root);
            if best.as_ref().is_none_or(|b| full.len() < b.len()) {
                best = Some(full);
            }
        }
    }

    let cycle = best
        .filter(|path| path.len() >= 3)
        .unwrap_or_else(|| vec![root, root]);
    cycle
        .iter()
        .map(|&node| compat::clean_def_path(tcx, node))
        .collect::<Vec<_>>()
        .join(" -> ")
}

/// Lift any `_match_k` / `_block_k` / `_struct_k` module `DefId` to its
/// enclosing standalone `zfn` module `DefId` in O(1) via [`Program::module`].
fn top_level_owner<'tcx>(prog: &Program<'tcx>, node: DefId) -> DefId {
    match prog.module(node) {
        Some(ModuleRef::Match(m)) => m.root_fn.0,
        Some(ModuleRef::Block(b)) => b.owner_fn.0,
        Some(ModuleRef::StructLit(s)) => s.owner_fn.0,
        Some(ModuleRef::Hole(h)) => h.owner_fn.0,
        _ => node,
    }
}
