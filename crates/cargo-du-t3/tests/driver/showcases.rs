//! Driver verification of `du_t3::std`, downstream stdlib usage, and all four
//! flagship showcase crates (`tensor`, `protocol`, `bytecode`, `registry`).

use crate::common::{Env, workspace_root};

/// The standard library itself is written in `du_t3::program!`, so every one
/// of its domains and operations is discovered and verified by the driver:
/// exhaustiveness, strict arm bounds, explicit ATB index bindings, the closed
/// world, Size-Change Termination (including `Reverse`, which recurses through
/// `Snoc`, and `Index`, which recurses on its `Fin` index), and the Phase 2B
/// solver checks. It must compile cleanly, with no diagnostic at all.
#[test]
fn std_compiles_cleanly_under_driver() {
    let env = Env::new();
    let out = env.compile_std();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "du_t3::std failed under du-t3-driver:\n{stderr}"
    );
    assert!(
        !stderr.contains("warning") && !stderr.contains("[dtt]"),
        "unexpected diagnostics for du_t3::std under du-t3-driver:\n{stderr}"
    );
}

/// A downstream crate uses the standard library through the facade
/// `du_t3::std`: its literal macros, its associated operations, and matches
/// on its upstream domains (including the indexed `Vec` with an explicit
/// `N = ...` binding) all pass the driver's checks.
#[test]
fn std_downstream_crate_under_driver() {
    let env = Env::new();

    let passing = r#"
du_t3::setup!();
use du_t3::std::{TBool, TFin, TList, TNat, TOption, TPair, TResult, TVec};

du_t3::program! {
    extern TNat::Add is zfn;

    /// The sum of a downstream vector of natural numbers.
    zfn Total<V: TVec::Value<TNat::AsType>>: TNat::Value {
        use du_t3::std::TVec::intro::*;
        match V as TVec::Value<TNat::AsType, N: TNat::Value = V::N> {
            VNil<TNat::AsType> => TNat::Zero,
            VCons<TNat::AsType, Head: TNat::Value, Tail: TVec::Value<TNat::AsType>> =>
                TNat::Add<Head, Total<Tail>>,
        }
    }
}

fn assert_defeq<L: IsDefEq<R>, R: HasEval>() {}
pub fn checks() {
    type Two = TNat::lit!(2);
    type Three = TNat::lit!(3);
    assert_defeq::<TNat::Add<Two, Three>, TNat::lit!(5)>();
    assert_defeq::<TNat::Mul<Two, Three>, TNat::lit!(6)>();
    assert_defeq::<TNat::Sub<TNat::lit!(5), Two>, Three>();
    assert_defeq::<TNat::Lt<Two, Three>, TBool::True>();
    assert_defeq::<TNat::EqNat<Two, Two>, TBool::True>();

    type Evens = TList::lit![TNat::AsType; TNat::Zero, Two];
    assert_defeq::<TList::Reverse<TNat::AsType, Evens>, TList::lit![TNat::AsType; Two, TNat::Zero]>();

    type Ab = TVec::lit![TNat::AsType; TNat::lit!(9), TNat::lit!(8)];
    type Ba = TVec::lit![TNat::AsType; TNat::lit!(8), TNat::lit!(9)];
    assert_defeq::<TVec::Reverse<TNat::AsType, Ab>, Ba>();
    assert_defeq::<TVec::Index<TNat::AsType, Ab, TFin::lit!(1 below 2)>, TNat::lit!(8)>();
    assert_defeq::<TVec::Index<TNat::AsType, Ba, TFin::lit!(1 below 2)>, TNat::lit!(9)>();
    assert_defeq::<
        TVec::Index<TNat::AsType, TVec::Append<TNat::AsType, Ab, Ba>, TFin::lit!(2 below 4)>,
        TNat::lit!(8),
    >();
    assert_defeq::<Total<Ab>, TNat::lit!(17)>();

    assert_defeq::<TOption::IsSome<TNat::AsType, TOption::Some<TNat::AsType, Two>>, TBool::True>();
    assert_defeq::<TOption::UnwrapOr<TNat::AsType, TOption::None<TNat::AsType>, Two>, Two>();
    assert_defeq::<
        TResult::IsOk<TNat::AsType, TBool::AsType, TResult::Err<TNat::AsType, TBool::AsType, TBool::True>>,
        TBool::False,
    >();

    type Vec1 = TVec::lit![TNat::AsType; One];
    type Vec3 = TVec::lit![TNat::AsType; Three];
    type PairNat = TPair::AsType<TNat::AsType, TNat::AsType>;
    type Zipped = TVec::Zip<TNat::AsType, TNat::AsType, Vec3, Vec1>;
    type ZHead = TVec::Head<PairNat, TNat::Zero, Zipped>;
    type Swapped = TPair::Swap<TNat::AsType, TNat::AsType, ZHead>;
    assert_defeq::<TPair::Fst<TNat::AsType, TNat::AsType, Swapped>, Three>();
    assert_defeq::<TPair::Snd<TNat::AsType, TNat::AsType, Swapped>, One>();
}
type One = TNat::Succ<TNat::Zero>;
"#;
    let out = env.compile_inline("std_downstream_passing", passing, false);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "downstream use of du_t3::std should compile cleanly under du-t3-driver:\n{stderr}"
    );
    assert!(
        !stderr.contains("warning") && !stderr.contains("[dtt]"),
        "unexpected diagnostics for downstream use of du_t3::std:\n{stderr}"
    );

    let missing_arm = r#"
du_t3::setup!();
use du_t3::std::{TNat, TOption};

du_t3::program! {
    zfn Partial<O: TOption::Value<TNat::AsType>>: TNat::Value {
        use du_t3::std::TOption::intro::*;
        match O as TOption::Value<TNat::AsType> {
            Some<TNat::AsType, Val: TNat::Value> => Val,
        }
    }
}
"#;
    let out = env.compile_inline("std_downstream_missing_arm", missing_arm, false);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success(),
        "a non-exhaustive match on du_t3::std::TOption should fail under du-t3-driver"
    );
    assert!(
        stderr.contains("[dtt] non-exhaustive match") && stderr.contains("missing `None`"),
        "expected the exhaustiveness diagnostic on the upstream Option domain:\n{stderr}"
    );
    for forbidden in ["E0046", "E0275"] {
        assert!(
            !stderr.contains(forbidden),
            "did not expect `{forbidden}` (Phase 2A should have preempted it):\n{stderr}"
        );
    }

    let missing_atb = r#"
du_t3::setup!();
use du_t3::std::{TNat, TVec};

du_t3::program! {
    zfn Length<V: TVec::Value<TNat::AsType>>: TNat::Value {
        use du_t3::std::TVec::intro::*;
        match V as TVec::Value<TNat::AsType> {
            VNil<TNat::AsType> => TNat::Zero,
            VCons<TNat::AsType, Head: TNat::Value, Tail: TVec::Value<TNat::AsType>> => TNat::Zero,
        }
    }
}
"#;
    let out = env.compile_inline("std_downstream_missing_atb", missing_atb, false);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success(),
        "omitting `N = ...` on a match over du_t3::std::TVec should fail under du-t3-driver"
    );
    assert!(
        stderr.contains("[dtt] match on indexed domain")
            && stderr.contains("must explicitly bind index `N`"),
        "expected the ATB diagnostic on the upstream Vec domain:\n{stderr}"
    );
}

/// The `examples/tensor` showcase expresses its shape algebra in
/// `du_t3::program!` over `du_t3::std`'s `TList`, `TNat`, and `TBool`, and its
/// runtime storage in plain Rust (`TensorBuf::Data`, `DenseTensor`, matrix
/// kernels). Every emitted module and every runtime helper must compile
/// cleanly under `du-t3-driver`, with no warning and no `[dtt]` diagnostic.
#[test]
fn showcase_tensor_compiles_cleanly_under_driver() {
    let env = Env::new();
    let src = workspace_root().join("examples/tensor/src/lib.rs");
    let out = env.compile("du_t3_example_tensor_driver_check", &src, false);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "examples/tensor failed under du-t3-driver:\n{stderr}"
    );
    assert!(
        !stderr.contains("warning") && !stderr.contains("[dtt]"),
        "unexpected diagnostics for examples/tensor under du-t3-driver:\n{stderr}"
    );
}

/// The `examples/protocol` showcase indexes a protocol handle by a phase and a
/// credit count, computes `CanSend` / `IsClosed` / `Grant` over those indices,
/// and drives a lifetime-parameterized `zstruct` transport. Every emitted
/// module must compile cleanly under `du-t3-driver`, with no warning and no
/// `[dtt]` diagnostic.
#[test]
fn showcase_protocol_compiles_cleanly_under_driver() {
    let env = Env::new();
    let src = workspace_root().join("examples/protocol/src/lib.rs");
    let out = env.compile("du_t3_example_protocol_driver_check", &src, false);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "examples/protocol failed under du-t3-driver:\n{stderr}"
    );
    assert!(
        !stderr.contains("warning") && !stderr.contains("[dtt]"),
        "unexpected diagnostics for examples/protocol under du-t3-driver:\n{stderr}"
    );
}

/// The `examples/bytecode` showcase indexes every instruction by its operand
/// stack depth before and after execution, composes programs through `Seq`
/// only at matching depths, and drives a stateful `Executable` record plus the
/// `Chunk` runtime. Every emitted module must compile cleanly under
/// `du-t3-driver`, with no warning and no `[dtt]` diagnostic.
#[test]
fn showcase_bytecode_compiles_cleanly_under_driver() {
    let env = Env::new();
    let src = workspace_root().join("examples/bytecode/src/lib.rs");
    let out = env.compile("du_t3_example_bytecode_driver_check", &src, false);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "examples/bytecode failed under du-t3-driver:\n{stderr}"
    );
    assert!(
        !stderr.contains("warning") && !stderr.contains("[dtt]"),
        "unexpected diagnostics for examples/bytecode under du-t3-driver:\n{stderr}"
    );
}

/// The `examples/registry` showcase computes each table's row width and
/// nullable-column count from a `TVec` schema of `ColSpec` records, indexes
/// runtime columns through bounded `TFin` indices, and dispatches a
/// heterogeneous `Vec<Box<dyn ColSpec::AsDynTrait>>`. Every emitted module and
/// every runtime helper must compile cleanly under `du-t3-driver`, with no
/// warning and no `[dtt]` diagnostic.
#[test]
fn showcase_registry_compiles_cleanly_under_driver() {
    let env = Env::new();
    let src = workspace_root().join("examples/registry/src/lib.rs");
    let out = env.compile("du_t3_example_registry_driver_check", &src, false);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "examples/registry failed under du-t3-driver:\n{stderr}"
    );
    assert!(
        !stderr.contains("warning") && !stderr.contains("[dtt]"),
        "unexpected diagnostics for examples/registry under du-t3-driver:\n{stderr}"
    );
}
