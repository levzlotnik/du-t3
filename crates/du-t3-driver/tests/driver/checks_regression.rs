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
