//! Integration tests for verbatim `zstruct` `type` items (unbounded types,
//! GATs, `where` clauses, defaults), stateful `zenum` constructors (`Ctor<...>
//! { field: Ty }` + `pub fn new`), and mixing inline `Schema::Value { ... }`
//! with external `Schema::Data<Special<...>>` arms in a `zfn`.

du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    /// A stateful runtime record used as a non-ZST `OfType<Cell::AsType>`
    /// domain element.
    zstruct Cell {
        const SCALE: i32 = 1;
        fn get(&self) -> i32;
    }

    /// A `zstruct` with an unbounded GAT `type Obj<X>;` and generic `fmap`.
    zstruct GeneralFunctor {
        type Obj<X>;
        fn fmap<X, Y, F: Fn(&X) -> Y>(fx: Self::Obj<X>, f: F) -> Self::Obj<Y>;
    }

    /// A `zstruct` functor over real runtime `OfType<T>` witnesses.
    zstruct LeutenantFunctor<T: Type> {
        type Obj<X: OfType<T>>: OfType<T>;
        fn fmap<X: OfType<T>, Y: OfType<T>, F: Fn(&X) -> Y>(
            fx: Self::Obj<X>,
            f: F,
        ) -> Self::Obj<Y>;
    }

    /// A stateful `zenum` wrapping any `X: OfType<T>` at runtime.
    zenum Boxed<T: Type> {
        Wrap<T, X: OfType<T>> { value: X },
    }

    /// Mixed ZST and stateful `zenum` constructors.
    zenum SchemaKind {
        /// Plain ZST constructor.
        UnitKind,
        /// Stateful constructor carrying a runtime `X: Cell::Value` and a tag string.
        CellKind<X: Cell::Value> {
            x: X,
            tag: &'static str,
        },
        /// Constructor selecting an external hand-implemented `Schema::Data`.
        SpecialKind<N: TNat::Value>,
    }

    /// Stateful indexed GADT constructor.
    zenum Tagged: <Depth: TNat::Value> -> Type {
        Leaf { value: i32 } => Tagged::Value<Depth = TNat::Zero>,
        Branch<K: TNat::Value, Child: Tagged::Value<Depth = K>> {
            label: &'static str,
            child: Child,
        } => Tagged::Value<Depth = TNat::Succ<K>>,
    }

    /// Target schema record with an unbounded associated `type Payload;`.
    zstruct Schema {
        type Payload;
        const TAG: &'static str;
        fn describe() -> &'static str;
    }
}

/// Concrete `Cell` witness storing an `i32`.
pub struct IntCell(pub i32);

impl Cell::Interface for IntCell {
    fn get(&self) -> i32 {
        self.0
    }
}

/// Concrete `Cell` witness storing a scaled `i32`.
pub struct ScaledCell(pub i32);

impl Cell::Interface for ScaledCell {
    const SCALE: i32 = 10;

    fn get(&self) -> i32 {
        self.0 * Self::SCALE
    }
}

/// `GeneralFunctor` witness for `Vec`.
pub struct VecFunctor;

impl GeneralFunctor::Interface for VecFunctor {
    type Obj<X> = Vec<X>;

    fn fmap<X, Y, F: Fn(&X) -> Y>(fx: Vec<X>, f: F) -> Vec<Y> {
        fx.iter().map(f).collect()
    }
}

/// `LeutenantFunctor<T>` witness mapping `X: OfType<T>` to `X` itself.
pub struct IdFunctor;

impl<T: Type> LeutenantFunctor::Interface<T> for IdFunctor {
    type Obj<X: OfType<T>> = X;

    fn fmap<X: OfType<T>, Y: OfType<T>, F: Fn(&X) -> Y>(fx: X, f: F) -> Y {
        f(&fx)
    }
}

/// External `Schema::Interface` witness returned directly via `Schema::Data`.
pub struct SpecialSchema<N: TNat::Value>(core::marker::PhantomData<N>);

impl<N: TNat::Value> Schema::Interface for SpecialSchema<N> {
    type Payload = [u8; 4];
    const TAG: &'static str = "special";

    fn describe() -> &'static str {
        "external-data-witness"
    }
}

du_t3::program! {
    /// Mixes inline `Schema::Value { ... }` arms with an external
    /// `Schema::Data<SpecialSchema<N>>` arm in the same `zfn` match.
    zfn ToSchema<K: SchemaKind::Value>: Schema::Value {
        use SchemaKind::intro::*;
        match K {
            UnitKind => Schema::Value {
                type Payload = ();
                const TAG: &'static str = "unit";
                fn describe() -> &'static str { "inline-unit" }
            },
            CellKind<X: Cell::Value> => Schema::Value {
                type Payload = X;
                const TAG: &'static str = "cell";
                fn describe() -> &'static str { "inline-cell" }
            },
            SpecialKind<N: TNat::Value> => Schema::Data<SpecialSchema<N>>,
        }
    }

    /// Inline `GeneralFunctor` literal using a GAT `type Obj<X> = Option<X>;`.
    zfn OptionFunctorLit<U: Unit::Value>: GeneralFunctor::Value {
        GeneralFunctor::Value {
            type Obj<X> = Option<X>;
            fn fmap<X, Y, F: Fn(&X) -> Y>(fx: Option<X>, f: F) -> Option<Y> {
                fx.as_ref().map(f)
            }
        }
    }

    /// Matches a stateful indexed GADT `Tagged` to compute its depth.
    zfn TaggedDepth<T: Tagged::Value>: TNat::Value {
        use Tagged::intro::*;
        match T as Tagged::Value<Depth: TNat::Value = T::Depth> {
            Leaf => TNat::Zero,
            Branch<K: TNat::Value, Child: Tagged::Value<Depth = K>> =>
                TNat::Succ<TaggedDepth<Child>>,
        }
    }
}

fn assert_defeq<L: IsDefEq<R>, R: HasEval>() {}

#[test]
fn general_functor_gat_and_inline_lit() {
    use GeneralFunctor::Expr as _;

    type VecF = GeneralFunctor::Data<VecFunctor>;
    type VecInt = GeneralFunctor::Obj<VecF, i32>;
    let nums: VecInt = vec![1, 2, 3];
    let doubled = VecF::fmap(nums, |n| n * 2);
    assert_eq!(doubled, vec![2, 4, 6]);

    type OptF = OptionFunctorLit<Unit::Tt>;
    let mapped = OptF::fmap(Some(21i32), |n| n * 2);
    assert_eq!(mapped, Some(42));
}

#[test]
fn leutenant_functor_over_stateful_dtt_cells() {
    use Cell::Value as _;
    use LeutenantFunctor::Value as _;

    type IdF = LeutenantFunctor::Data<Cell::AsType, IdFunctor>;
    let start = Cell::Data::new(IntCell(7));
    let scaled = IdF::fmap(start, |c| Cell::Data::new(ScaledCell(c.get() + 1)));
    assert_eq!(scaled.get(), 80);

    let wrapped = Boxed::Wrap::<Cell::AsType, _>::new(scaled);
    assert_eq!(wrapped.value.get(), 80);
}

#[test]
fn stateful_zenum_ctors_and_mixed_schema_dispatch() {
    use Cell::Value as _;
    use Schema::Expr as _;

    let k = SchemaKind::CellKind::new(Cell::Data::new(IntCell(99)), "price");
    assert_eq!(k.x.get(), 99);
    assert_eq!(k.tag, "price");

    type SUnit = ToSchema<SchemaKind::UnitKind>;
    type SCell = ToSchema<SchemaKind::CellKind<Cell::Data<IntCell>>>;
    type SSpec = ToSchema<SchemaKind::SpecialKind<TNat::lit!(4)>>;

    assert_eq!(SUnit::TAG, "unit");
    assert_eq!(SUnit::describe(), "inline-unit");
    assert_eq!(SCell::TAG, "cell");
    assert_eq!(SCell::describe(), "inline-cell");
    assert_eq!(SSpec::TAG, "special");
    assert_eq!(SSpec::describe(), "external-data-witness");

    let payload: Schema::Payload<Eval<SCell>> = Cell::Data::new(IntCell(5));
    assert_eq!(payload.get(), 5);
    let raw: Schema::Payload<Eval<SSpec>> = [1, 2, 3, 4];
    assert_eq!(raw, [1, 2, 3, 4]);

    let leaf = Tagged::Leaf::new(10);
    let branch = Tagged::Branch::<TNat::Zero, _>::new("root", leaf);
    assert_eq!(branch.label, "root");
    assert_eq!(branch.child.value, 10);
    assert_defeq::<
        TaggedDepth<Tagged::Branch<TNat::Zero, Tagged::Leaf>>,
        TNat::lit!(1),
    >();
}
