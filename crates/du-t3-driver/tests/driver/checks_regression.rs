//! Regression tests for Phase 2B ordering and hole-taint skipping: a `?hole`
//! in one function must never hide real `solver`/`def_eq` errors in another.

use std::fs;
use std::path::PathBuf;

use du_t3_driver::diag::{DiagKind, Severity};
use du_t3_driver::service::WorkspaceService;

use crate::common::{unique_temp_dir, workspace_root};

/// Build a temporary single-crate Cargo project with `source`.
fn fixture(tag: &str, source: &str) -> PathBuf {
    let root = unique_temp_dir(tag);
    fs::create_dir_all(root.join("src")).expect("create fixture src");
    let du_t3_dir = workspace_root().join("crates/du-t3");
    let manifest = format!(
        "[package]\n\
         name = \"checks_fixture\"\n\
         version = \"0.0.0\"\n\
         edition = \"2024\"\n\
         \n\
         [workspace]\n\
         \n\
         [dependencies]\n\
         du-t3 = {{ path = \"{}\" }}\n",
        du_t3_dir.display()
    );
    fs::write(root.join("Cargo.toml"), manifest).expect("write manifest");
    fs::write(root.join("src/lib.rs"), source).expect("write source");
    let lock = workspace_root().join("Cargo.lock");
    if lock.is_file() {
        fs::copy(lock, root.join("Cargo.lock")).expect("copy Cargo.lock");
    }
    let toolchain = workspace_root().join("rust-toolchain.toml");
    if toolchain.is_file() {
        fs::copy(toolchain, root.join("rust-toolchain.toml")).expect("copy toolchain");
    }
    root
}

/// A `?hole` in `WithHole` must not suppress the real field-type mismatch in
/// `WrongField` during `check` (both hole modes) or `fill_holes`.
#[test]
fn hole_in_one_fn_does_not_hide_real_error_in_another() {
    const SOURCE: &str = r#"
du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    use zfn TNat::Add as _;

    zenum Small {
        S0,
        S1,
    }

    zstruct Packet {
        type Lo: Small::Value;
    }

    zfn WithHole<N: TNat::Value>: TNat::Value {
        TNat::Add<?hole, N>
    }

    zfn WrongField<U: Unit::Value>: Packet::Value {
        Packet::Value { type Lo = TNat::Zero; }
    }
}
"#;
    let root = fixture("checks-hole-other-fn", SOURCE);
    let service = WorkspaceService::new(root.clone());

    for include_holes in [false, true] {
        let result = service
            .check(None, include_holes, 0, None)
            .expect("check succeeds");
        assert!(!result.ok, "crate with a wrong field must fail: {result:#?}");
        let non_hole_errors: Vec<_> = result
            .diagnostics
            .iter()
            .filter(|d| d.kind != DiagKind::TypedHole && d.severity == Severity::Error)
            .collect();
        assert!(
            non_hole_errors
                .iter()
                .any(|d| d.kind == DiagKind::StructFieldTypeMismatch),
            "expected the real WrongField struct-field mismatch (include_holes={include_holes}): {result:#?}"
        );
        assert!(
            !non_hole_errors
                .iter()
                .any(|d| d.message.contains("WithHole")),
            "unfinished hole in WithHole must not cascade into a false error: {result:#?}"
        );
        let hole_diags = result
            .diagnostics
            .iter()
            .filter(|d| d.kind == DiagKind::TypedHole)
            .count();
        if include_holes {
            assert_eq!(hole_diags, 1, "typed hole diagnostic missing: {result:#?}");
        } else {
            assert_eq!(hole_diags, 0, "typed hole diagnostics must be hidden: {result:#?}");
        }
    }

    let filled = service
        .fill_holes(&[("WithHole::hole".to_string(), "N".to_string())], false, None)
        .expect("fill_holes runs");
    assert!(
        !filled.typechecks,
        "fill_holes must still surface the unrelated real WrongField error: {filled:#?}"
    );
    assert!(
        filled
            .errors
            .iter()
            .any(|d| d.kind == DiagKind::StructFieldTypeMismatch),
        "expected WrongField mismatch in fill_holes errors: {filled:#?}"
    );

    let _ = fs::remove_dir_all(&root);
}

/// Filling a hole in `B` with an ill-typed expression must fail even while a
/// different function `A` still has an unfinished hole.
#[test]
fn buggy_fill_is_caught_while_another_fn_still_has_a_hole() {
    const SOURCE: &str = r#"
du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    use zfn TNat::Add as _;

    zenum Small {
        S0,
        S1,
    }

    zfn A<N: TNat::Value>: TNat::Value {
        TNat::Add<?hole, N>
    }

    zfn B<N: TNat::Value>: Small::Value {
        ?pick
    }

    zfn UseA<N: TNat::Value>: TNat::Value {
        A<N>
    }
}
"#;
    let root = fixture("checks-buggy-fill", SOURCE);
    let service = WorkspaceService::new(root.clone());

    let checked = service.check(None, false, 0, None).expect("check succeeds");
    assert!(
        !checked.ok && checked.holes_summary.total == 2,
        "expected exactly two hidden holes and no non-hole errors: {checked:#?}"
    );
    assert!(
        !checked
            .diagnostics
            .iter()
            .any(|d| d.kind != DiagKind::TypedHole && d.severity == Severity::Error),
        "unrelated holes must not produce cascade errors: {checked:#?}"
    );

    let bad = service
        .fill_holes(&[("B::pick".to_string(), "TNat::Zero".to_string())], false, None)
        .expect("buggy fill runs");
    assert!(
        !bad.typechecks,
        "buggy fill of B::pick must be rejected while A::hole remains: {bad:#?}"
    );
    assert!(
        bad.errors
            .iter()
            .any(|d| d.kind == DiagKind::ReturnTypeMismatch && d.message.contains('B')),
        "expected a ReturnTypeMismatch on B: {bad:#?}"
    );

    let good = service
        .fill_holes(&[("B::pick".to_string(), "Small::S0".to_string())], false, None)
        .expect("good fill runs");
    assert!(
        good.typechecks,
        "valid fill of B::pick must typecheck while A::hole remains: {good:#?}"
    );
    assert!(
        good.remaining_holes_in_touched_files
            .keys()
            .any(|key| key.contains("A::hole")),
        "A::hole should remain in its touched file: {good:#?}"
    );

    let _ = fs::remove_dir_all(&root);
}

/// A generic `zstruct` field projection inside a compute-block `let` must
/// neither panic nor produce a false `let_bound_mismatch`, a genuinely
/// ill-typed `let` must still be rejected, and domain-discovery queries must
/// keep working while Phase 2A/2B reports errors.
#[test]
fn generic_zstruct_projection_let_is_sound_and_errors_keep_domain_queries() {
    const SOURCE: &str = r#"
du_t3::setup!();
use du_t3::std::TBool;

du_t3::program! {
    zenum Small {
        S0,
        S1,
    }

    zstruct Wrap {
        type Lo: Small::Value;
    }

    zfn ProjMid<A: Wrap::Value>: Small::Value {
        let L: Small::Value = Wrap::Lo<A>;
        L
    }

    zfn WrongLet<A: Wrap::Value>: Wrap::Value {
        let L: Small::Value = TBool::True;
        let W: Wrap::Value = Wrap::Value { type Lo = Small::S0; };
        W
    }
}
"#;
    let root = fixture("checks-proj-let", SOURCE);
    let service = WorkspaceService::new(root.clone());

    let checked = service.check(None, false, 0, None).expect("check succeeds");
    assert!(!checked.ok, "WrongLet must keep the crate failing: {checked:#?}");
    assert!(
        checked
            .diagnostics
            .iter()
            .any(|d| d.kind == DiagKind::LetBoundMismatch && d.message.contains("WrongLet")),
        "expected WrongLet let_bound_mismatch: {checked:#?}"
    );
    assert!(
        !checked
            .diagnostics
            .iter()
            .any(|d| d.message.contains("ProjMid")),
        "generic zstruct projection let must not produce a false diagnostic: {checked:#?}"
    );

    let domain = service
        .list_domain("Wrap", None)
        .expect("list_domain works despite Phase 2B errors");
    assert_eq!(domain.kind, "zstruct");

    let arms = service
        .suggest_arms("Small", None)
        .expect("suggest_arms works despite Phase 2B errors");
    assert!(!arms.arms.is_empty(), "Small arms missing: {arms:#?}");

    let program = service
        .list_program(None, None, Some("zstruct"), None)
        .expect("list_program works despite Phase 2B errors");
    assert!(
        program.items.iter().any(|item| item.name.ends_with("Wrap")),
        "Wrap missing from list_program: {program:#?}"
    );

    let found = service
        .find_by_type(Some("Wrap"), None, None, 50, None)
        .expect("find_by_type works despite Phase 2B errors");
    assert!(found.total > 0, "expected entries mentioning Wrap: {found:#?}");

    let _ = fs::remove_dir_all(&root);
}

/// An ill-typed nested `zfn` call in a `zstruct`-literal field RHS is diagnosed
/// cleanly as `StructFieldTypeMismatch`, while valid shallow, nested-projection,
/// and `let`-bound calls compile with zero false positives.
#[test]
fn nested_call_in_struct_literal_field_is_clean_and_precise() {
    const SOURCE: &str = r#"
du_t3::setup!();
use du_t3::std::{TBool, TNat};

du_t3::program! {
    zstruct Wrap {
        type Bit: TBool::Value;
        type Num: TNat::Value;
    }

    zstruct Sum {
        type Out: TBool::Value;
    }

    zfn Flip<X: TBool::Value>: TBool::Value {
        match X {
            TBool::True => TBool::False,
            TBool::False => TBool::True,
        }
    }

    zfn GoodSimple<B: TBool::Value>: Sum::Value {
        Sum::Value {
            type Out = Flip<B>;
        }
    }

    zfn GoodLet<A: Wrap::Value>: Sum::Value {
        let B: TBool::Value = Flip<Wrap::Bit<A>>;
        Sum::Value {
            type Out = B;
        }
    }

    zfn GoodNestedProj<A: Wrap::Value>: Sum::Value {
        Sum::Value {
            type Out = Flip<Wrap::Bit<A>>;
        }
    }

    zfn Bad<A: Wrap::Value>: Sum::Value {
        Sum::Value {
            type Out = Flip<Wrap::Num<A>>;
        }
    }
}
"#;
    let root = fixture("checks-nested-call-field", SOURCE);
    let service = WorkspaceService::new(root.clone());
    let checked = service.check(None, false, 0, None).expect("check succeeds");

    assert!(!checked.ok, "Bad must fail the check: {checked:#?}");
    let errors: Vec<_> = checked
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    let bad = errors
        .iter()
        .find(|d| {
            d.kind == DiagKind::StructFieldTypeMismatch
                && d.message.contains("field `Out` of `Sum` in `Bad`")
        })
        .unwrap_or_else(|| panic!("missing clean nested-call diagnostic: {checked:#?}"));
    assert!(
        bad.message.contains("nested call `Flip<Wrap::Num<A>>`")
            && bad.message.contains("`du_t3::std::TBool::Value`"),
        "unexpected diagnostic message: {bad:#?}"
    );
    assert_eq!(
        errors.len(),
        1,
        "GoodSimple, GoodLet, and GoodNestedProj must not false-positive: {checked:#?}"
    );
    assert!(
        !errors.iter().any(|d| {
            d.message.contains("GoodSimple")
                || d.message.contains("GoodLet")
                || d.message.contains("GoodNestedProj")
        }),
        "valid nested/let-bound calls must stay clean: {checked:#?}"
    );

    const FORBIDDEN: [&str; 12] = [
        "Canonical",
        "HasEval",
        "__NF",
        "Elim::Rec",
        "Evaluator",
        "__CanCall",
        "__LocalEval",
        "__du_t3",
        "_struct_",
        "_match_",
        "_block_",
        "Dtt::",
    ];
    for text in checked
        .diagnostics
        .iter()
        .map(|d| d.message.clone())
        .chain(checked.rustc_errors.iter().cloned())
    {
        for needle in FORBIDDEN {
            assert!(
                !text.contains(needle),
                "diagnostic leaked internal ABI token `{needle}`: {text}"
            );
        }
        assert!(
            !text
                .split(|c: char| !c.is_alphanumeric() && c != '_')
                .any(|token| token == "_"),
            "diagnostic leaked placeholder `_`: {text}"
        );
    }

    let _ = fs::remove_dir_all(&root);
}

/// A match arm whose expression is only `OfType<TNat::AsType>` cannot satisfy
/// the stronger `TNat::Value` return bound even though its inferred `AsType`
/// matches; Phase 2 must report the structured return-bound error itself.
#[test]
fn arm_returning_of_type_only_cannot_satisfy_value_bound() {
    const SOURCE: &str = r#"
du_t3::setup!();
use du_t3::std::{TNat, TVec};

du_t3::program! {
    use zenum TNat;
    use zenum TVec;
    use zfn TNat::Add;

    zfn PairSum<V: TVec::Value<TNat::AsType>>: TNat::Value {
        match V as TVec::Value<TNat::AsType, N: TNat::Value = V::N> {
            TVec::VNil<TNat::AsType> => TNat::Zero,
            TVec::VCons<TNat::AsType, Head: OfType<TNat::AsType>, Tail: TVec::Value<TNat::AsType>> =>
                match Tail as TVec::Value<TNat::AsType, N: TNat::Value = Tail::N> {
                    TVec::VNil<TNat::AsType> => Head,
                    TVec::VCons<TNat::AsType, Head2: OfType<TNat::AsType>, Tail2: TVec::Value<TNat::AsType>> =>
                        Add<Head, Add<Head2, PairSum<Tail2>>>,
                },
        }
    }
}
"#;
    let root = fixture("checks-of-type-only-arm", SOURCE);
    let service = WorkspaceService::new(root.clone());
    let checked = service
        .check(None, false, 0, None)
        .expect("check succeeds");
    assert!(!checked.ok, "arm must not satisfy TNat::Value: {checked:#?}");
    let structured: Vec<_> = checked
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error && d.message.contains("PairSum"))
        .collect();
    assert!(
        !structured.is_empty(),
        "Phase 2 must report the PairSum return-bound mismatch: {checked:#?}"
    );
    let _ = fs::remove_dir_all(&root);
}

/// `inspect_hole` matchable arms must specialize domain coordinate bounds
/// (so `TVec::Value<TNat::AsType>` renders `Head: TNat::Value`), qualify
/// constructor paths, keep non-indexed scrutinee hints arity-correct, and
/// suggest generic `OfType<T>` value-returning std zfns such as `TVec::Index`.
#[test]
fn hole_guidance_specializes_coords_and_suggests_of_type_helpers() {
    const SOURCE: &str = r#"
du_t3::setup!();
use du_t3::std::{TBool, TFin, TNat, TVec};

du_t3::program! {
    use zenum TNat;
    use zenum TFin;
    use zenum TVec;

    zfn PairSum<V: TVec::Value<TNat::AsType>>: TNat::Value {
        ?vec_pair_sum
    }

    zfn VecIndex<T: Type, V: TVec::Value<T>, I: TFin::Value<N = V::N>>: OfType<T> {
        ?vec_index
    }

    zfn NonIndexed<A: TBool::Value>: TBool::Value {
        ?non_indexed
    }
}
"#;
    let root = fixture("hole-guidance-coords", SOURCE);
    let service = WorkspaceService::new(root.clone());

    let pair_sum = service
        .inspect_hole("PairSum::vec_pair_sum", 20, None)
        .expect("inspect PairSum hole");
    let binding = pair_sum
        .matchable_bindings
        .iter()
        .find(|binding| binding.name == "V")
        .expect("PairSum V matchable binding");
    assert!(
        binding
            .arms
            .iter()
            .any(|arm| arm.contains("du_t3::std::TVec::VCons")
                && arm.contains("Head: du_t3::std::TNat::Value")),
        "specialized VCons arm missing: {binding:#?}"
    );
    assert!(
        !binding
            .arms
            .iter()
            .any(|arm| arm.contains("OfType<du_t3::std::TNat::AsType>")),
        "raw generic OfType field bound leaked into specialized arm: {binding:#?}"
    );
    assert!(
        binding.snippet.starts_with("match V as du_t3::std::TVec::Value<..., N = ...> {"),
        "indexed scrutinee hint changed: {binding:#?}"
    );

    let vec_index = service
        .inspect_hole("VecIndex::vec_index", 20, None)
        .expect("inspect VecIndex hole");
    assert!(
        vec_index
            .suggestions
            .functions
            .iter()
            .any(|template| template.contains("TVec::Index")),
        "OfType<T> hole must suggest TVec::Index: {vec_index:#?}"
    );

    let non_indexed = service
        .inspect_hole("NonIndexed::non_indexed", 20, None)
        .expect("inspect NonIndexed hole");
    let binding = non_indexed
        .matchable_bindings
        .iter()
        .find(|binding| binding.name == "A")
        .expect("NonIndexed A matchable binding");
    assert_eq!(
        binding.scrutinee_hint.as_deref(),
        Some("du_t3::std::TBool::Value"),
        "non-indexed zenum hint must not carry `<...>`: {binding:#?}"
    );
    assert!(
        binding
            .arms
            .iter()
            .any(|arm| arm.starts_with("du_t3::std::TBool::True")),
        "constructor arms must be path-qualified: {binding:#?}"
    );

    let _ = fs::remove_dir_all(&root);
}

/// Applying a multiline hole fill must indent continuation lines to match the
/// surrounding source indentation so the applied file stays clean.
#[test]
fn multiline_hole_fill_preserves_surrounding_indentation() {
    const SOURCE: &str = r#"
du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    zfn Multi<N: TNat::Value>: TNat::Value {
        ?body
    }
}
"#;
    let root = fixture("hole-indent-fill", SOURCE);
    let service = WorkspaceService::new(root.clone());
    let replacement = "match N {\n    TNat::Zero => TNat::Zero,\n    TNat::Succ<K: TNat::Value> => TNat::Succ<K>,\n}";
    let result = service
        .fill_holes(
            &[("Multi::body".to_string(), replacement.to_string())],
            true,
            None,
        )
        .expect("fill_holes runs");
    assert!(
        result.typechecks && result.applied,
        "multiline fill must typecheck and apply: {result:#?}"
    );
    let content = fs::read_to_string(root.join("src/lib.rs")).expect("read filled lib.rs");
    assert!(
        content.contains(
            "        match N {\n            TNat::Zero => TNat::Zero,\n            TNat::Succ<K: TNat::Value> => TNat::Succ<K>,\n        }"
        ),
        "continuation lines were not indented to match the hole:\n{content}"
    );
    let _ = fs::remove_dir_all(&root);
}

/// A direct `D: IsDefEq<Rhs>` bound on a `Value`-typed runtime parameter is
/// rejected by rustc with a confusing `E0284` on the `Value` bound. The driver
/// must surface a single deduplicated `[dtt]` diagnostic pointing at clean
/// userspace alternatives (even across multi-method `impl` blocks).
#[test]
fn direct_is_def_eq_on_value_param_is_diagnosed() {
    const SOURCE: &str = r#"
du_t3::setup!();
use du_t3::std::TNat;
use std::marker::PhantomData;

du_t3::program! {
    zenum Dummy {
        D0,
    }
}

pub struct Tx<D: TNat::Value> {
    pub depth: PhantomData<D>,
}

impl<D: TNat::Value> Tx<D>
where
    D: IsDefEq<TNat::Zero>,
{
    pub fn commit(self) {}
    pub fn rollback(self) {}
}
"#;
    let root = fixture("value-param-def-eq", SOURCE);
    let service = WorkspaceService::new(root.clone());
    let result = service
        .check(None, false, 0, None)
        .expect("check runs");
    assert!(!result.ok, "direct value-param IsDefEq must fail: {result:#?}");
    let matching: Vec<_> = result
        .diagnostics
        .iter()
        .filter(|d| d.kind == DiagKind::ValueParamDefEq)
        .collect();
    assert_eq!(
        matching.len(),
        1,
        "impl-level direct value-param IsDefEq must be deduplicated across methods: {matching:#?}"
    );
    let diag = matching[0];
    assert!(
        diag.message.starts_with("[dtt] "),
        "diagnostic must carry the [dtt] prefix: {diag:#?}"
    );
    assert!(
        diag.message.contains("Value`-typed parameter")
            && diag.message.contains(":=")
            && diag.message.contains("EqNat")
            && diag.message.contains("check_eq"),
        "diagnostic must explain the trap and userspace remedies: {diag:#?}"
    );
    assert!(
        !diag.message.contains("HasEval") && !diag.message.contains("__NF"),
        "diagnostic must stay in userspace Value color: {diag:#?}"
    );
    let _ = fs::remove_dir_all(&root);
}

/// The boolean zfn-application encoding
/// (`TNat::EqNat<...>: IsDefEq<TBool::True>`) is the supported userspace form
/// and must not trigger the value-param lint.
#[test]
fn zfn_application_is_def_eq_on_value_param_is_accepted() {
    const SOURCE: &str = r#"
du_t3::setup!();
use du_t3::std::{TBool, TNat};
use std::marker::PhantomData;

du_t3::program! {
    zenum Dummy {
        D0,
    }
}

pub struct Tx<D: TNat::Value> {
    pub depth: PhantomData<D>,
}

impl<D: TNat::Value> Tx<D> {
    pub fn commit(self)
    where
        TNat::EqNat<D, TNat::Zero>: IsDefEq<TBool::True>,
    {
    }
}
"#;
    let root = fixture("value-param-def-eq-ok", SOURCE);
    let service = WorkspaceService::new(root.clone());
    let result = service
        .check(None, false, 0, None)
        .expect("check runs");
    assert!(
        result.ok,
        "zfn-application gate must typecheck: {result:#?}"
    );
    assert!(
        !result
            .diagnostics
            .iter()
            .any(|d| d.kind == DiagKind::ValueParamDefEq),
        "zfn-application gate must not trigger ValueParamDefEq: {result:#?}"
    );
    let _ = fs::remove_dir_all(&root);
}

/// `list_domain` and `show_definition` return actionable guidance when queried
/// for unknown domains or upstream stdlib items.
#[test]
fn list_domain_and_show_definition_upstream_hints() {
    const SOURCE: &str = r#"
du_t3::setup!();
use du_t3::std::{TList, TNat, TOption};

du_t3::program! {
    zenum LocalTag { A, B }
}
"#;
    let root = fixture("upstream-lookup-hints", SOURCE);
    let service = WorkspaceService::new(root.clone());

    let tnat = service
        .list_domain("du_t3::std::TNat", None)
        .expect("list_domain resolves stdlib TNat");
    assert_eq!(tnat.name, "du_t3::std::TNat");

    let missing_dom = service
        .list_domain("NoSuchDomain", None)
        .expect_err("unknown domain errors");
    assert!(
        missing_dom.contains("available domains:") && missing_dom.contains("du_t3::std::TNat"),
        "unknown domain error should list available domains: {missing_dom}"
    );

    let upstream_dom = service
        .show_definition("TOption", None)
        .expect("show_definition resolves upstream domain TOption");
    assert_eq!(upstream_dom.name, "du_t3::std::TOption");
    assert!(
        upstream_dom.source.contains("zenum TOption"),
        "expected TOption surface snippet: {upstream_dom:#?}"
    );

    let upstream_fn = service
        .show_definition("TList::Map", None)
        .expect_err("upstream zfn redirects with signature");
    assert!(
        upstream_fn.contains("upstream")
            && upstream_fn.contains("TList::Map")
            && upstream_fn.contains("list_domain"),
        "upstream zfn hint missing: {upstream_fn}"
    );

    let _ = fs::remove_dir_all(&root);
}

/// When a crate has not yet referenced `du_t3` (e.g., an untyped crate about
/// to be upgraded), `list_domain` explains why no DTT domains are loaded yet.
#[test]
fn list_domain_in_unloaded_crate_hints_setup() {
    const SOURCE: &str = r#"
/// Plain Rust crate before `du_t3::setup!();` is added.
pub fn answer() -> usize {
    42
}
"#;
    let root = fixture("unloaded-du-t3-hint", SOURCE);
    let service = WorkspaceService::new(root.clone());
    let err = service
        .list_domain("TNat", None)
        .expect_err("unloaded crate cannot find TNat");
    assert!(
        err.contains("du_t3::setup!()"),
        "unloaded crate error should suggest adding du_t3::setup!(): {err}"
    );
    let _ = fs::remove_dir_all(&root);
}
