//! Driver checks for surface features, associated `zfn`s in `impl Dom` blocks,
//! stateful `zstruct` runtime methods, and lifetime-parameterized constructs.

use crate::common::Env;

#[test]
fn surface_features_under_driver() {
    let env = Env::new();

    let passing = r#"
du_t3::setup!();
use du_t3_corpus::{Config, Mode, Nat};

du_t3::program! {
    use du_t3_corpus::{Add, IsDoubleZero} is zfn;

    zenum Boxed<T: Type> {
        Empty<T>,
        Full<T, C: OfType<T>>,
    }

    /// Inferred `match` on a parameter.
    zfn Triple<N: Nat::Value>: Nat::Value {
        match N {
            Nat::Zero => Nat::Zero,
            Nat::Succ<K: Nat::Value> => Nat::Succ<Nat::Succ<Nat::Succ<Triple<K>>>>,
        }
    }
    /// `{ let ...; match ... }` with an inferred scrutinee type on the `let`.
    zfn FlipTwice<N: Nat::Value>: Mode::Value {
        {
            let Once: Mode::Value = IsDoubleZero<N>;
            match Once {
                Mode::Fast => Mode::Safe,
                Mode::Safe => Mode::Fast,
            }
        }
    }

    /// Inline struct literal in a constructor argument.
    zfn MakeFull<U: Unit::Value>: Boxed::Value<Config::AsType> {
        Boxed::Full<Config::AsType, Config::Value {
            type Tag = Mode::Safe;
            const MAX_RETRIES: usize = 2;
            fn label() -> &'static str { "inline" }
        }>
    }

    /// `where` precondition riding every clause.
    zfn Guarded<N: Nat::Value>: Mode::Value
    where
        Add<N, Nat::Zero>: IsDefEq<N>,
    {
        match N {
            Nat::Zero => Mode::Safe,
            Nat::Succ<K: Nat::Value> => Mode::Fast,
        }
    }
}

fn assert_defeq<L: IsDefEq<R>, R: HasEval>() {}
pub fn checks() {
    type One = Nat::Succ<Nat::Zero>;
    type Three = Nat::Succ<Nat::Succ<One>>;
    assert_defeq::<Triple<One>, Three>();
    assert_defeq::<FlipTwice<Nat::Zero>, Mode::Safe>();
    assert_defeq::<Guarded<One>, Mode::Fast>();
}
"#;
    let out = env.compile_inline("surface_passing", passing, true);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "surface features should compile cleanly under du-t3-driver:\n{stderr}"
    );
    assert!(
        !stderr.contains("warning"),
        "unexpected warnings under du-t3-driver:\n{stderr}"
    );

    let bad_let_in_block_match = r#"
du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    use du_t3_corpus::Double is zfn;

    zfn BadLetBlockMatch<N: Nat::Value>: Mode::Value {
        {
            let S: Mode::Value = Double<N>;
            match S {
                Mode::Fast => Mode::Safe,
                Mode::Safe => Mode::Fast,
            }
        }
    }
}
"#;
    let out = env.compile_inline("surface_bad_let", bad_let_in_block_match, true);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "bad let in a match-tailed block should fail");
    assert!(
        stderr.contains("[dtt] let binding `S`")
            && stderr.contains("Mode::")
            && stderr.contains("Nat::AsType"),
        "expected the let binding diagnostic:\n{stderr}"
    );
    for forbidden in ["E0275", "E0271", "E0277"] {
        assert!(
            !stderr.contains(forbidden),
            "did not expect `{forbidden}` (Phase 2B should have preempted it):\n{stderr}"
        );
    }

    let bad_tail_scrutinee = r#"
du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    use du_t3_corpus::Double is zfn;

    zfn BadTailScrutinee<N: Nat::Value>: Mode::Value {
        {
            let Keep: Mode::Value = Mode::Safe;
            match Double<N> as Mode::Value {
                Mode::Fast => Keep,
                Mode::Safe => Keep,
            }
        }
    }
}
"#;
    let out = env.compile_inline("surface_bad_tail_scrut", bad_tail_scrutinee, true);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success(),
        "ill-typed expression scrutinee in a block tail should fail"
    );
    assert!(
        stderr.contains("[dtt] match scrutinee")
            && stderr.contains("Mode::")
            && stderr.contains("Nat::AsType"),
        "expected the scrutinee diagnostic on the block-tail match:\n{stderr}"
    );
    for forbidden in ["E0275", "E0271", "E0277"] {
        assert!(
            !stderr.contains(forbidden),
            "did not expect `{forbidden}` (Phase 2B should have preempted it):\n{stderr}"
        );
    }

    let incomplete_inline_literal = r#"
du_t3::setup!();
use du_t3_corpus::{Config, Mode};

du_t3::program! {
    zenum Boxed<T: Type> {
        Empty<T>,
        Full<T, C: OfType<T>>,
    }

    zfn MakeFull<U: Unit::Value>: Boxed::Value<Config::AsType> {
        Boxed::Full<Config::AsType, Config::Value {
            type Tag = Mode::Safe;
        }>
    }
}
"#;
    let out = env.compile_inline(
        "surface_incomplete_inline",
        incomplete_inline_literal,
        true,
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success(),
        "incomplete inline struct literal should fail"
    );
    assert!(
        stderr.contains("[dtt] incomplete")
            && stderr.contains("`const MAX_RETRIES`")
            && stderr.contains("`fn label`"),
        "expected the incomplete-literal diagnostic:\n{stderr}"
    );
    assert!(
        !stderr.contains("E0046"),
        "did not expect `E0046` (Phase 2A should have preempted it):\n{stderr}"
    );

    let non_exhaustive_inferred = r#"
du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    zfn MissingArm<N: Nat::Value>: Mode::Value {
        use Nat::intro::*;
        use Mode::intro::*;
        match N {
            Nat::Zero => Mode::Fast,
        }
    }
}
"#;
    let out = env.compile_inline("surface_missing_arm", non_exhaustive_inferred, true);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success(),
        "non-exhaustive inferred match should fail under du-t3-driver"
    );
    assert!(
        stderr.contains("[dtt] non-exhaustive match")
            && stderr.contains("missing `Succ`"),
        "expected the exhaustiveness diagnostic:\n{stderr}"
    );
}

/// Associated `zfn`s lowered inside `impl Dom { ... }` are discovered and
/// verified exactly like top-level ones: their `AsTerm` and `App` expressions
/// register with `Dtt::Expr` wherever their module is nested, so Phase 2A/2B
/// see the `HasEval` arms, `_match_k::Matcher` impls, and recursive self-calls
/// of `Dom::Name` under the receiver sugar `Self`.
#[test]
fn associated_zfns_in_impl_blocks_under_driver() {
    let env = Env::new();

    let domains = r#"
    du_t3::setup!();
    use du_t3_corpus::{Mode, Nat};

    du_t3::program! {
        zenum Bool {
            Tt,
            Ff,
        }

        zenum IVec<T: Type>: <N: Nat::Value> -> Type {
            INil<T> => IVec::Value<T, N = Nat::Zero>,
            ICons<T, Head: OfType<T>, Tail: IVec::Value<T, N = NPrev>>
                => IVec::Value<T, N = Nat::Succ<NPrev>>,
        }
    "#;

    let passing = format!(
        r#"{domains}
        impl zenum Bool {{
            /// Negation on the receiver.
            zfn Not<Self>: Bool::Value {{
                use Bool::intro::*;
                match Self {{
                    Tt => Ff,
                    Ff => Tt,
                }}
            }}

            /// Conjunction on the receiver, through a compute block and a
            /// nested match on a `let` binding (a sibling associated `zfn`
            /// is named through its domain: `Bool::Not`).
            zfn And<Self, Other: Bool::Value>: Bool::Value {{
                {{
                    let NotSelf: Bool::Value = Bool::Not<Self>;
                    match NotSelf {{
                        Bool::Tt => Bool::Ff,
                        Bool::Ff => Other,
                    }}
                }}
            }}
        }}

        /// A second block for the same domain: the receiver's index.
        impl<T: Type> zenum IVec<T> {{
            zfn Length<Self>: Nat::Value {{
                Self::N
            }}

            zfn IsEmpty<Self>: Mode::Value {{
                use IVec::intro::*;
                match Self as IVec::Value<T, N: Nat::Value = Self::N> {{
                    INil<T> => Mode::Fast,
                    ICons<T, Head: OfType<T>, Tail: IVec::Value<T>> => Mode::Safe,
                }}
            }}
        }}
    }}

    fn assert_defeq<L: IsDefEq<R>, R: HasEval>() {{}}
    pub fn checks() {{
        assert_defeq::<Bool::Not<Bool::Tt>, Bool::Ff>();
        assert_defeq::<Bool::Not<Bool::Ff>, Bool::Tt>();
        assert_defeq::<Bool::And<Bool::Tt, Bool::Tt>, Bool::Tt>();
        assert_defeq::<Bool::And<Bool::Tt, Bool::Ff>, Bool::Ff>();
        assert_defeq::<Bool::And<Bool::Ff, Bool::Tt>, Bool::Ff>();
        type INat = IVec::ICons<Nat::AsType, Nat::Zero, IVec::INil<Nat::AsType>>;
        assert_defeq::<IVec::Length<Nat::AsType, INat>, Nat::Succ<Nat::Zero>>();
        assert_defeq::<IVec::IsEmpty<Nat::AsType, IVec::INil<Nat::AsType>>, Mode::Fast>();
        assert_defeq::<IVec::IsEmpty<Nat::AsType, INat>, Mode::Safe>();
    }}
    "#
    );
    let out = env.compile_inline("assoc_passing", &passing, true);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "associated zfn program should compile cleanly under du-t3-driver:\n{stderr}"
    );
    assert!(
        !stderr.contains("warning"),
        "unexpected warnings under du-t3-driver:\n{stderr}"
    );

    let missing_arm = format!(
        r#"{domains}
        impl zenum Bool {{
            zfn MissingArm<Self>: Bool::Value {{
                use Bool::intro::*;
                match Self {{
                    Tt => Ff,
                }}
            }}
        }}
    }}
    "#
    );
    let out = env.compile_inline("assoc_missing_arm", &missing_arm, true);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success(),
        "an associated zfn with a missing arm should fail under du-t3-driver"
    );
    assert!(
        stderr.contains("[dtt] non-exhaustive match") && stderr.contains("missing `Ff`"),
        "expected the exhaustiveness diagnostic on the associated zfn:\n{stderr}"
    );
    for forbidden in ["E0046", "E0275"] {
        assert!(
            !stderr.contains(forbidden),
            "did not expect `{forbidden}` (Phase 2A should have preempted it):\n{stderr}"
        );
    }

    let missing_atb = format!(
        r#"{domains}
        impl zenum Bool {{
            zfn MissingIndex<Self, T: Type, V: du_t3_corpus::Vec::Value<T>>: Mode::Value {{
                use du_t3_corpus::Vec::intro::*;
                match V as du_t3_corpus::Vec::Value<T> {{
                    VNil<T> => Mode::Fast,
                    VCons<T, Head: OfType<T>, Tail: du_t3_corpus::Vec::Value<T>> => Mode::Safe,
                }}
            }}
        }}
    }}
    "#
    );
    let out = env.compile_inline("assoc_missing_atb", &missing_atb, true);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success(),
        "an indexed receiver matched without its `N = ...` binding should fail under du-t3-driver"
    );
    assert!(
        stderr.contains("[dtt] match on indexed domain")
            && stderr.contains("must explicitly bind index `N`"),
        "expected the ATB diagnostic on the associated zfn:\n{stderr}"
    );
    for forbidden in ["E0046", "E0275"] {
        assert!(
            !stderr.contains(forbidden),
            "did not expect `{forbidden}` (Phase 2A should have preempted it):\n{stderr}"
        );
    }

    let non_terminating = format!(
        r#"{domains}
        impl zenum Bool {{
            /// The recursive call passes the receiver through unchanged.
            zfn Spin<Self>: Bool::Value {{
                Spin<Self>
            }}
        }}
    }}
    "#
    );
    let out = env.compile_inline("assoc_nonterm", &non_terminating, true);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success(),
        "a non-terminating associated zfn should fail under du-t3-driver"
    );
    assert!(
        stderr.contains("[dtt] potential non-termination in `Bool::Spin`"),
        "expected the termination diagnostic on the associated zfn:\n{stderr}"
    );
}

/// Stateful `zstruct` runtime methods (`&self`, `&mut self`, default bodies,
/// `AsDynTrait`) and lifetime-parameterized `zenum` / `zstruct` / `decl zfn` /
/// `zfn` compile cleanly under `du-t3-driver`, with no diagnostic at all.
#[test]
fn stateful_zstruct_and_lifetimes_under_driver() {
    let env = Env::new();

    let passing = r#"
du_t3::setup!();
use du_t3_corpus::{Borrowed, BorrowedList, Handler, Nat};

struct Counter;
impl Handler::Interface for Counter {
    const ID: usize = 1;
    fn kind() -> &'static str { "counter" }
    fn bump(&mut self, by: usize) -> usize { by }
    fn consume(self) -> usize { 0 }
}

fn check_stateful() {
    use Handler::Value as _;
    let mut h = Handler::Data::new(Counter);
    let _ = h.describe();
    let _ = h.label();
    let _ = h.bump(2);
    let dyn_h: &dyn Handler::AsDynTrait = &h;
    let _ = dyn_h.label();
}

struct StrRef<'a>(&'a str);
impl<'a> Borrowed::Interface<'a> for StrRef<'a> {
    fn get(&self) -> &'a str { self.0 }
}

du_t3::program! {
    /// A lifetime-parameterized Pi signature.
    decl zfn BorrowOp { 'a } <L: BorrowedList::Value<'a>> -> Nat::Value;

    /// The length of a lifetime-parameterized borrowed list.
    zfn BorrowLen<'a, L: BorrowedList::Value<'a>>: Nat::Value {
        use BorrowedList::intro::*;
        match L as BorrowedList::Value<'a> {
            BNil<'a> => Nat::Zero,
            BCons<'a, Head: Nat::Value, Tail: BorrowedList::Value<'a>> =>
                Nat::Succ<BorrowLen<'a, Tail>>,
        }
    }

    /// A lifetime-carrying `decl zfn` implementation via Pi attachment.
    zfn BorrowOpImpl<'a, L: BorrowedList::Value<'a>>: Nat::Value {
        BorrowLen<'a, L>
    }
    impl<'a> zfn BorrowOp { 'a } <L> for BorrowOpImpl<'a, L>;
}

type BOne = BorrowedList::BCons<'static, Nat::Zero, BorrowedList::BNil<'static>>;

fn assert_defeq<L: IsDefEq<R>, R: HasEval>() {}
pub fn checks() {
    use Borrowed::Value as _;
    check_stateful();
    assert_defeq::<BorrowLen<'static, BOne>, Nat::Succ<Nat::Zero>>();
    assert_defeq::<
        BorrowOp::App<'static, BorrowOp::Lambda<'static, BorrowOpImpl__Lambda>, BOne>,
        Nat::Succ<Nat::Zero>,
    >();
    let owned = String::from("borrowed");
    let record = Borrowed::Data::new(StrRef(owned.as_str()));
    let _ = record.len();
}
"#;
    let out = env.compile_inline("stateful_lifetime_passing", passing, true);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "stateful zstruct and lifetimes should compile cleanly under du-t3-driver:\n{stderr}"
    );
    assert!(
        !stderr.contains("warning") && !stderr.contains("[dtt]"),
        "unexpected diagnostics under du-t3-driver:\n{stderr}"
    );
}

/// Verbatim `zstruct` `type` items (unbounded types, GATs, default consts),
/// stateful `zenum` constructors (`Ctor<...> { field: Ty }` + `pub fn new`),
/// and `zfn` arms returning external `Schema::Data<Special<...>>` compile
/// cleanly under `du-t3-driver` with zero warnings and zero `[dtt]` errors.
#[test]
fn gat_zstruct_and_stateful_zenum_under_driver() {
    let env = Env::new();
    let passing = r#"
du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    /// Unbounded GAT `zstruct` with generic `fmap`.
    zstruct GeneralFunctor {
        type Obj<X>;
        fn fmap<X, Y, F: Fn(&X) -> Y>(fx: Self::Obj<X>, f: F) -> Self::Obj<Y>;
    }

    /// Stateful `zenum` constructor mixed with a ZST constructor.
    zenum Kind {
        Empty,
        Val<N: TNat::Value> { raw: usize },
    }

    /// Record with an unbounded `type Payload;` and default const.
    zstruct Schema {
        type Payload;
        const VERSION: u32 = 1;
        fn tag() -> &'static str;
    }
}

pub struct Special<N>(core::marker::PhantomData<N>);
impl<N: TNat::Value> Schema::Interface for Special<N> {
    type Payload = [u8; 2];
    fn tag() -> &'static str { "special" }
}

du_t3::program! {
    /// Inline GAT struct literal.
    zfn OptFunctor<U: Unit::Value>: GeneralFunctor::Value {
        GeneralFunctor::Value {
            type Obj<X> = Option<X>;
            fn fmap<X, Y, F: Fn(&X) -> Y>(fx: Option<X>, f: F) -> Option<Y> {
                fx.as_ref().map(f)
            }
        }
    }

    /// Mixes inline `Schema::Value { ... }` with external `Schema::Data<Special<N>>`.
    zfn KindToSchema<K: Kind::Value>: Schema::Value {
        use Kind::intro::*;
        match K {
            Empty => Schema::Value {
                type Payload = ();
                fn tag() -> &'static str { "empty" }
            },
            Val<N: TNat::Value> => Schema::Data<Special<N>>,
        }
    }
}

pub fn exercise() -> usize {
    use GeneralFunctor::Value as _;
    use Schema::Value as _;
    let v = Kind::Val::<TNat::lit!(3)>::new(7);
    let mapped = <Eval<OptFunctor<Unit::Tt>>>::fmap(Some(v.raw), |x| x + 1);
    let _ = <Eval<KindToSchema<Kind::Val<TNat::lit!(3)>>>>::tag();
    mapped.unwrap_or(0)
}
"#;
    let out = env.compile_inline("gat_stateful_passing", passing, true);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "GAT zstruct and stateful zenum should compile cleanly under du-t3-driver:\n{stderr}"
    );
    assert!(
        !stderr.contains("warning") && !stderr.contains("[dtt]"),
        "unexpected diagnostics under du-t3-driver:\n{stderr}"
    );
}
