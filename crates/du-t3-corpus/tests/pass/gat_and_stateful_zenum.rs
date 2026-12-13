//! Integration tests for verbatim `zstruct` `type` items (unbounded types,
//! GATs, `where` clauses, defaults), stateful `zenum` constructors (`Ctor<...>
//! { field: Ty }` + `pub fn new`), and mixing inline `Schema::AsTrait { ... }`
//! with external `Schema::Data<Special<...>>` arms in a `zfn`.

du_t3::setup!();
use du_t3::std::{TFn, TNat};

du_t3::program! {
    /// A stateful runtime record used as a non-ZST `TypeCheck<Cell::AsType>`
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

    /// A `zstruct` functor over real runtime `TypeCheck<T>` witnesses
    /// (for instance stateful `Cell::Data<...>` values).
    zstruct LeutenantFunctor<T: Type> {
        type Obj<X: TypeCheck<T>>: TypeCheck<T>;
        fn fmap<X: TypeCheck<T>, Y: TypeCheck<T>, F: Fn(&X) -> Y>(
            fx: Self::Obj<X>,
            f: F,
        ) -> Self::Obj<Y>;
    }

    /// A stateful `zenum` wrapping any `X: TypeCheck<T>` at runtime.
    zenum Boxed<T: Type> {
        Wrap<T, X: TypeCheck<T>> { value: X },
    }

    /// A pure DTT endofunctor over `Type` and `TFn`.
    zstruct BiggerFunctor {
        type Obj<T: Type>: Type;
        type FMap<X: Type, Y: Type, F: TFn::AsTrait<X, Y>>:
            TFn::AsTrait<Self::Obj<X>, Self::Obj<Y>>;
    }

    /// Mixed ZST and stateful `zenum` constructors.
    zenum SchemaKind {
        /// Plain ZST constructor.
        UnitKind,
        /// Stateful constructor carrying a runtime `X: Cell::AsTrait` and a
        /// tag string; `pub fn new` hides `_dtt_phantom`.
        CellKind<X: Cell::AsTrait> {
            x: X,
            tag: &'static str,
        },
        /// Constructor selecting an external hand-implemented `Schema::Data`.
        SpecialKind<N: TNat::AsTrait>,
    }

    /// Stateful indexed GADT constructor.
    zenum Tagged: <Depth: TNat::AsTrait> -> Type {
        Leaf { value: i32 } => Tagged::AsTrait<Depth = TNat::Zero>,
        Branch<K: TNat::AsTrait, Child: Tagged::AsTrait<Depth = K>> {
            label: &'static str,
            child: Child,
        } => Tagged::AsTrait<Depth = TNat::Succ<K>>,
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

/// `LeutenantFunctor<T>` witness mapping `X: TypeCheck<T>` to `X` itself
/// (identity endofunctor over real runtime `TypeCheck<T>` values).
pub struct IdFunctor;

impl<T: Type> LeutenantFunctor::Interface<T> for IdFunctor {
    type Obj<X: TypeCheck<T>> = X;

    fn fmap<X: TypeCheck<T>, Y: TypeCheck<T>, F: Fn(&X) -> Y>(fx: X, f: F) -> Y {
        f(&fx)
    }
}

/// External `Schema::Interface` witness returned directly via `Schema::Data`.
pub struct SpecialSchema<N: TNat::AsTrait>(core::marker::PhantomData<N>);

impl<N: TNat::AsTrait> Schema::Interface for SpecialSchema<N> {
    type Payload = [u8; 4];
    const TAG: &'static str = "special";

    fn describe() -> &'static str {
        "external-data-witness"
    }
}

/// `BiggerFunctor` witness for the identity endofunctor on `Type` and `TFn`.
pub struct IdBiggerFunctor;

impl BiggerFunctor::Interface for IdBiggerFunctor {
    type Obj<T: Type> = T;
    type FMap<X: Type, Y: Type, F: TFn::AsTrait<X, Y>> = F;
}

du_t3::program! {
    /// Mixes inline `Schema::AsTrait { ... }` arms with an external
    /// `Schema::Data<SpecialSchema<N>>` arm in the same `zfn` match.
    zfn ToSchema<K: SchemaKind::AsTrait>: Schema::AsTrait {
        use SchemaKind::intro::*;
        match K {
            UnitKind => Schema::AsTrait {
                type Payload = ();
                const TAG: &'static str = "unit";
                fn describe() -> &'static str { "inline-unit" }
            },
            CellKind<X: Cell::AsTrait> => Schema::AsTrait {
                type Payload = X;
                const TAG: &'static str = "cell";
                fn describe() -> &'static str { "inline-cell" }
            },
            SpecialKind<N: TNat::AsTrait> => Schema::Data<SpecialSchema<N>>,
        }
    }

    /// Inline `GeneralFunctor` literal using a GAT `type Obj<X> = Option<X>;`.
    zfn OptionFunctorLit<U: Unit::AsTrait>: GeneralFunctor::AsTrait {
        GeneralFunctor::AsTrait {
            type Obj<X> = Option<X>;
            fn fmap<X, Y, F: Fn(&X) -> Y>(fx: Option<X>, f: F) -> Option<Y> {
                fx.as_ref().map(f)
            }
        }
    }

    /// Matches a stateful indexed GADT `Tagged` to compute its depth.
    zfn TaggedDepth<T: Tagged::AsTrait>: TNat::AsTrait {
        use Tagged::intro::*;
        match T as Tagged::AsTrait<Depth: TNat::AsTrait = T::Depth> {
            Leaf => TNat::Zero,
            Branch<K: TNat::AsTrait, Child: Tagged::AsTrait<Depth = K>> =>
                TNat::Succ<TaggedDepth::Call<Child>>,
        }
    }

    /// Unary `TNat` successor attached to `TFn` for testing `BiggerFunctor`.
    zfn Inc<N: TNat::AsTrait>: TNat::AsTrait {
        TNat::Succ<N>
    }
    impl<X: TypeCheck<TNat::AsType>> Inc<X> as TFn<A = TNat::AsType, B = TNat::AsType>(X)
    where
        X: TNat::AsTrait;
}

fn assert_defeq<L: IsDefEq<R>, R: Eval>() {}

#[test]
fn general_functor_gat_and_inline_lit() {
    use GeneralFunctor::AsTrait as _;

    type VecF = GeneralFunctor::Data<VecFunctor>;
    type VecInt = GeneralFunctor::Obj<VecF, i32>;
    let nums: VecInt = vec![1, 2, 3];
    let doubled = VecF::fmap(nums, |n| n * 2);
    assert_eq!(doubled, vec![2, 4, 6]);

    type OptF = OptionFunctorLit::Call<Unit::Tt>;
    let mapped = OptF::fmap(Some(21i32), |n| n * 2);
    assert_eq!(mapped, Some(42));
}

#[test]
fn leutenant_functor_over_stateful_dtt_cells() {
    use Cell::AsTrait as _;
    use LeutenantFunctor::AsTrait as _;

    type IdF = LeutenantFunctor::Data<Cell::AsType, IdFunctor>;
    let start = Cell::Data::new(IntCell(7));
    let scaled = IdF::fmap(start, |c| Cell::Data::new(ScaledCell(c.get() + 1)));
    assert_eq!(scaled.get(), 80);

    let wrapped = Boxed::Wrap::<Cell::AsType, _>::new(scaled);
    assert_eq!(wrapped.value.get(), 80);
}

#[test]
fn bigger_functor_on_type_and_tfn() {
    type IdF = BiggerFunctor::Data<IdBiggerFunctor>;
    type IncFn = TFn::Lambda<TNat::AsType, TNat::AsType, Inc::AsTerm>;
    type MappedFn = BiggerFunctor::FMap<IdF, TNat::AsType, TNat::AsType, IncFn>;
    type Out = TFn::Call<
        BiggerFunctor::Obj<IdF, TNat::AsType>,
        BiggerFunctor::Obj<IdF, TNat::AsType>,
        MappedFn,
        TNat::lit!(2),
    >;
    assert_defeq::<Out, TNat::lit!(3)>();
}

#[test]
fn stateful_zenum_ctors_and_mixed_schema_dispatch() {
    use Cell::AsTrait as _;
    use Schema::AsTrait as _;

    let k = SchemaKind::CellKind::new(Cell::Data::new(IntCell(99)), "price");
    assert_eq!(k.x.get(), 99);
    assert_eq!(k.tag, "price");

    type SUnit = ToSchema::Call<SchemaKind::UnitKind>;
    type SCell = ToSchema::Call<SchemaKind::CellKind<Cell::Data<IntCell>>>;
    type SSpec = ToSchema::Call<SchemaKind::SpecialKind<TNat::lit!(4)>>;

    assert_eq!(SUnit::TAG, "unit");
    assert_eq!(SUnit::describe(), "inline-unit");
    assert_eq!(SCell::TAG, "cell");
    assert_eq!(SCell::describe(), "inline-cell");
    assert_eq!(SSpec::TAG, "special");
    assert_eq!(SSpec::describe(), "external-data-witness");

    let payload: Schema::Payload<SCell> = Cell::Data::new(IntCell(5));
    assert_eq!(payload.get(), 5);
    let raw: Schema::Payload<SSpec> = [1, 2, 3, 4];
    assert_eq!(raw, [1, 2, 3, 4]);

    let leaf = Tagged::Leaf::new(10);
    let branch = Tagged::Branch::new("root", leaf);
    assert_eq!(branch.label, "root");
    assert_eq!(branch.child.value, 10);
    assert_defeq::<
        TaggedDepth::Call<Tagged::Branch<TNat::Zero, Tagged::Leaf>>,
        TNat::lit!(1),
    >();
}
