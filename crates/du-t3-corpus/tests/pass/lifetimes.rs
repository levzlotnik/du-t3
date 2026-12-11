//! Lifetime-parameterized `zstruct`, `zenum`, `decl zfn`, and `zfn` tests.

du_t3::setup!();
use du_t3_corpus::*;
use crate::common::*;

/// A borrowed record witness storing a `&'a str`.
struct StrRef<'a>(&'a str);

impl<'a> Borrowed::Interface<'a> for StrRef<'a> {
    fn get(&self) -> &'a str {
        self.0
    }
}

#[test]
fn lifetime_parameterized_zstruct() {
    use Borrowed::AsTrait as _;

    let owned = String::from("hello");
    let h = Borrowed::Data::new(StrRef(owned.as_str()));
    assert_eq!(h.get(), "hello");
    assert_eq!(h.get_explicit(), "hello");
    assert_eq!(h.len(), 5);
    assert_eq!(h.label(), "hello");
    assert_eq!(h.as_inner().0, "hello");

    fn takes<'a>(h: &dyn Borrowed::AsDynTrait<'a>) -> &'a str {
        h.get()
    }
    let borrowed: &dyn Borrowed::AsDynTrait<'_> = &h;
    assert_eq!(takes(borrowed), "hello");

    fn boxed<'a>(s: &'a str) -> Box<dyn Borrowed::AsDynTrait<'a> + 'a> {
        Box::new(Borrowed::Data::new(StrRef(s)))
    }
    let b = boxed(owned.as_str());
    assert_eq!(b.get(), "hello");
    assert_eq!(b.len(), 5);
}

#[test]
fn lifetime_parameterized_zenum_and_zfn() {
    type BNilStatic = BorrowedList::BNil<'static>;
    type BOne = BorrowedList::BCons<'static, Nat::Zero, BNilStatic>;
    type BTwo = BorrowedList::BCons<'static, Nat::Succ<Nat::Zero>, BOne>;

    assert_defeq::<BorrowedLen::Call<'static, BNilStatic>, Nat::Zero>();
    assert_defeq::<BorrowedLen::Call<'static, BOne>, Nat::Succ<Nat::Zero>>();
    assert_defeq::<BorrowedLen::Call<'static, BTwo>, Nat::Succ<Nat::Succ<Nat::Zero>>>();

    assert_defeq::<
        BorrowOp::Call<'static, BorrowOp::Lambda<'static, BorrowOpImpl::AsTerm>, BTwo>,
        Nat::Succ<Nat::Succ<Nat::Zero>>,
    >();

    fn assert_borrowed<'a, B: Borrowed::AsTrait<'a>>() {}
    assert_borrowed::<'static, MakeEmptyBorrowed::Call<'static, Unit::Tt>>();

    assert_defeq::<BlockBorrowedLen::Call<'static, BTwo>, Nat::Succ<Nat::Succ<Nat::Zero>>>();
}

/// A borrowed record witness generic in both its lifetime and its type
/// parameter.
struct BorrowedBoxW<'a>(&'a str);

impl<'a> BorrowedBox::Interface<'a, Nat::AsType> for BorrowedBoxW<'a> {
    type Item = Nat::Zero;

    fn borrow(&self) -> &'a str {
        self.0
    }
}

#[test]
fn lifetime_and_type_parameterized_zstruct() {
    use BorrowedBox::AsTrait as _;

    type DStatic = BorrowedBox::Data<'static, Nat::AsType, BorrowedBoxW<'static>>;
    assert_defeq::<BorrowedBox::Item<'static, Nat::AsType, DStatic>, Nat::Zero>();

    let owned = String::from("mixed");
    let d = BorrowedBox::Data::new(BorrowedBoxW(owned.as_str()));
    assert_eq!(d.borrow(), "mixed");
    assert_eq!(d.as_inner().0, "mixed");

    type BorrowedStatic = Borrowed::Data<'static, StrRef<'static>>;
    assert_defeq::<Borrowed::Constant::Call<'static, BorrowedStatic>, Nat::Zero>();
}
