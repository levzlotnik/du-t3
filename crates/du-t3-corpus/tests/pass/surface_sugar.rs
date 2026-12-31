//! End-to-end passing tests for surface sugar: `if` / `else if` / `else`,
//! `match` / `if` inside `let` RHSs, `du_t3::eval!(...)`, `{literal}_{Domain}`
//! suffix sugar (including inferred `match {literal}_{Domain}` scrutinees),
//! tuple `match`, and `zstruct::Data` forwarding for `&Self` / `&mut Self`
//! returns.

du_t3::setup!();
use du_t3::std::{TBool, TNat, TStr};

du_t3::program! {
    extern TNat::{Add, EqNat, Lt} is zfn;

    zenum Flag {
        True,
        False,
    }

    zenum Boxed<T: Type> {
        Empty<T>,
    }

    zfn ClampZeroOrMax<A: TNat::Value, B: TNat::Value>: TNat::Value {
        if TNat::Lt<A, B> {
            A
        } else if TNat::EqNat<A, B> {
            0_TNat
        } else {
            B
        }
    }

    zfn MatchInLet<A: TNat::Value, B: TNat::Value>: TNat::Value {
        let Chosen: TNat::Value = match TNat::Lt<A, B> as TBool::Value {
            TBool::True => 1_TNat,
            TBool::False => 2_TNat,
        };
        let Bonus: TNat::Value = if TNat::EqNat<A, B> {
            10_TNat
        } else {
            0_TNat
        };
        TNat::Add<Chosen, Bonus>
    }

    zfn Greeting: TStr::Value {
        "hi"_TStr
    }

    zfn MatchLitScrut: TNat::Value {
        match 5_TNat {
            TNat::Zero => 0_TNat,
            TNat::Succ<K: TNat::Value> => K,
        }
    }

    zfn MatchLitTupleScrut: TNat::Value {
        match (2_TNat, 3_TNat) {
            (TNat::Zero, TNat::Zero) => 0_TNat,
            (TNat::Zero, TNat::Succ<Q: TNat::Value>) => Q,
            (TNat::Succ<P: TNat::Value>, TNat::Zero) => P,
            (TNat::Succ<P: TNat::Value>, TNat::Succ<Q: TNat::Value>) => TNat::Add<P, Q>,
        }
    }

    zfn MatchExprWithLitScrut: TNat::Value {
        match TNat::Add<2_TNat, 3_TNat> as TNat::Value {
            TNat::Zero => 0_TNat,
            TNat::Succ<K: TNat::Value> => K,
        }
    }

    zfn EqPair<A: TNat::Value, B: TNat::Value>: TBool::Value {
        match (A as TNat::Value, B as TNat::Value) {
            (TNat::Zero, TNat::Zero) => TBool::True,
            (TNat::Zero, TNat::Succ<Q: TNat::Value>) => TBool::False,
            (TNat::Succ<P: TNat::Value>, TNat::Zero) => TBool::False,
            (TNat::Succ<K: TNat::Value>, TNat::Succ<Q: TNat::Value>) => EqPair<K, Q>,
        }
    }

    zstruct Chain {
        fn val(&self) -> u32;
        fn me(&self) -> &Self;
        fn me_mut(&mut self) -> &mut Self;
    }

    zstruct Generator {
        type Val: Type;
        type Container: Boxed::Value<Self::Val>;
    }

    zstruct UnsizedHolder<A: core::fmt::Debug + ?Sized> {
        fn label(&self) -> &'static str;
    }
}

struct MyGen;
impl Generator::Interface for MyGen {
    type Val = TNat::AsType;
    type Container = Boxed::Empty<TNat::AsType>;
}

struct StrHolder;
impl UnsizedHolder::Interface<str> for StrHolder {
    fn label(&self) -> &'static str {
        "unsized-ok"
    }
}

struct Node(u32);

impl Chain::Interface for Node {
    fn val(&self) -> u32 {
        self.0
    }
    fn me(&self) -> &Self {
        self
    }
    fn me_mut(&mut self) -> &mut Self {
        self
    }
}

#[test]
fn if_else_and_match_in_let() {
    type Three = du_t3::eval!(ClampZeroOrMax<TNat::lit!(3), TNat::lit!(5)>);
    type Zero = du_t3::eval!(ClampZeroOrMax<TNat::lit!(4), TNat::lit!(4)>);
    type Two = du_t3::eval!(ClampZeroOrMax<TNat::lit!(7), TNat::lit!(2)>);

    assert_defeq::<Three, TNat::lit!(3)>();
    assert_defeq::<Zero, TNat::Zero>();
    assert_defeq::<Two, TNat::lit!(2)>();

    assert_defeq::<MatchInLet<TNat::lit!(1), TNat::lit!(3)>, TNat::lit!(1)>();
    assert_defeq::<MatchInLet<TNat::lit!(3), TNat::lit!(1)>, TNat::lit!(2)>();
    assert_defeq::<MatchInLet<TNat::lit!(3), TNat::lit!(3)>, TNat::lit!(12)>();

    assert_defeq::<Greeting, TStr::lit!("hi")>();
    assert_defeq::<MatchLitScrut, TNat::lit!(4)>();
    assert_defeq::<MatchLitTupleScrut, TNat::lit!(3)>();
    assert_defeq::<MatchExprWithLitScrut, TNat::lit!(4)>();
}

#[test]
fn zstruct_data_forwards_self_refs() {
    use Chain::Value as _;
    let mut n = Chain::Data::new(Node(10_u32));
    assert_eq!(n.me().val(), 10_u32);
    assert_eq!(n.me_mut().val(), 10_u32);
}

#[test]
fn tuple_match_desugars_cleanly() {
    assert_defeq::<EqPair<TNat::lit!(0), TNat::lit!(0)>, TBool::True>();
    assert_defeq::<EqPair<TNat::lit!(0), TNat::lit!(2)>, TBool::False>();
    assert_defeq::<EqPair<TNat::lit!(3), TNat::lit!(0)>, TBool::False>();
    assert_defeq::<EqPair<TNat::lit!(2), TNat::lit!(2)>, TBool::True>();
    assert_defeq::<EqPair<TNat::lit!(2), TNat::lit!(3)>, TBool::False>();
}

#[test]
fn empty_generic_zenum_ctor_has_const_new() {
    const _EMPTY: Boxed::Empty<TNat::AsType> = Boxed::Empty::new();
    const _FLAG: Flag::True = Flag::True::new();
}

#[test]
fn zstruct_self_assoc_bound_and_unsized_param() {
    use UnsizedHolder::Value as _;
    let _g = Generator::Data::new(MyGen);
    let h: UnsizedHolder::Data<str, StrHolder> = UnsizedHolder::Data::new(StrHolder);
    assert_eq!(h.label(), "unsized-ok");
}
