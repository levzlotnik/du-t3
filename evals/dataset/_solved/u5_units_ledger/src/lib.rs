//! Compile-time units-of-measure and multi-currency ledger.
//!
//! `Qty<M>` and `Money<C>` are `#[repr(transparent)]` wrappers, so the type
//! indices carry the invariants with zero runtime overhead. `Add`/`Sub` require
//! matching units or currencies, `Mul` uses a type-level unit-multiplication
//! table, and `FxRate<From, To>` converts money between currencies.

use core::fmt;
use core::marker::PhantomData;
use core::ops::{Add, Mul, Sub};

du_t3::setup!();
use du_t3::std::{TBool, TOption};

du_t3::program! {
    use zenum TOption;

    /// Physical measurement units.
    zenum Measure {
        Meter,
        Second,
        SquareMeter,
        MeterSecond,
        MeterPerSecond,
        SquareMeterPerSecond,
    }

    /// ISO-style currency tags.
    zenum Currency {
        USD,
        EUR,
        GBP,
        JPY,
    }

    /// Runtime display metadata for a unit.
    zstruct UnitInfo {
        const SYMBOL: &'static str;
    }

    /// Runtime display metadata for a currency.
    zstruct CurrencyInfo {
        const SYMBOL: &'static str;
    }

    /// Unit display metadata.
    zfn UnitInfoFor<M: Measure::Value>: UnitInfo::Value {
        use Measure::intro::*;
        match M {
            Meter => UnitInfo::Value {
                const SYMBOL: &'static str = "m";
            },
            Second => UnitInfo::Value {
                const SYMBOL: &'static str = "s";
            },
            SquareMeter => UnitInfo::Value {
                const SYMBOL: &'static str = "m²";
            },
            MeterSecond => UnitInfo::Value {
                const SYMBOL: &'static str = "m·s";
            },
            MeterPerSecond => UnitInfo::Value {
                const SYMBOL: &'static str = "m/s";
            },
            SquareMeterPerSecond => UnitInfo::Value {
                const SYMBOL: &'static str = "m²/s";
            },
        }
    }

    /// Currency display metadata.
    zfn CurrencyInfoFor<C: Currency::Value>: CurrencyInfo::Value {
        use Currency::intro::*;
        match C {
            USD => CurrencyInfo::Value {
                const SYMBOL: &'static str = "$";
            },
            EUR => CurrencyInfo::Value {
                const SYMBOL: &'static str = "€";
            },
            GBP => CurrencyInfo::Value {
                const SYMBOL: &'static str = "£";
            },
            JPY => CurrencyInfo::Value {
                const SYMBOL: &'static str = "¥";
            },
        }
    }

    /// Multiply `Meter` by `B`, if supported.
    zfn MulMeter<B: Measure::Value>: TOption::Value<Measure::AsType> {
        use Measure::intro::*;
        match B {
            Meter => TOption::Some<Measure::AsType, SquareMeter>,
            Second => TOption::Some<Measure::AsType, MeterSecond>,
            MeterPerSecond => TOption::Some<Measure::AsType, SquareMeterPerSecond>,
            SquareMeter => TOption::None<Measure::AsType>,
            MeterSecond => TOption::None<Measure::AsType>,
            SquareMeterPerSecond => TOption::None<Measure::AsType>,
        }
    }

    /// Multiply `Second` by `B`, if supported.
    zfn MulSecond<B: Measure::Value>: TOption::Value<Measure::AsType> {
        use Measure::intro::*;
        match B {
            Meter => TOption::Some<Measure::AsType, MeterSecond>,
            MeterPerSecond => TOption::Some<Measure::AsType, Meter>,
            Second => TOption::None<Measure::AsType>,
            SquareMeter => TOption::None<Measure::AsType>,
            MeterSecond => TOption::None<Measure::AsType>,
            SquareMeterPerSecond => TOption::None<Measure::AsType>,
        }
    }

    /// Multiply `MeterPerSecond` by `B`, if supported.
    zfn MulMeterPerSecond<B: Measure::Value>: TOption::Value<Measure::AsType> {
        use Measure::intro::*;
        match B {
            Second => TOption::Some<Measure::AsType, Meter>,
            Meter => TOption::Some<Measure::AsType, SquareMeterPerSecond>,
            MeterPerSecond => TOption::None<Measure::AsType>,
            SquareMeter => TOption::None<Measure::AsType>,
            MeterSecond => TOption::None<Measure::AsType>,
            SquareMeterPerSecond => TOption::None<Measure::AsType>,
        }
    }

    /// Multiply two units, returning `None` for unsupported combinations.
    zfn MulUnit<A: Measure::Value, B: Measure::Value>: TOption::Value<Measure::AsType> {
        use Measure::intro::*;
        match A {
            Meter => MulMeter<B>,
            Second => MulSecond<B>,
            MeterPerSecond => MulMeterPerSecond<B>,
            SquareMeter => TOption::None<Measure::AsType>,
            MeterSecond => TOption::None<Measure::AsType>,
            SquareMeterPerSecond => TOption::None<Measure::AsType>,
        }
    }
}

/// Unit and currency metadata are computed by `UnitInfoFor` and
/// `CurrencyInfoFor` inside `du_t3::program!`.
/// A quantity measured in unit `M`.
///
/// Adding quantities with different units fails to compile:
/// ```compile_fail
/// use du_t3_ds_u5_units_ledger::{Measure, Qty};
/// let _ = Qty::<Measure::Meter>::new(1.0) + Qty::<Measure::Second>::new(2.0);
/// ```
///
/// Multiplying units with no defined product fails to compile:
/// ```compile_fail
/// use du_t3_ds_u5_units_ledger::{Measure, Qty};
/// let _ = Qty::<Measure::SquareMeter>::new(1.0) * Qty::<Measure::Second>::new(2.0);
/// ```
#[repr(transparent)]
pub struct Qty<M: Measure::Value> {
    value: f64,
    _unit: PhantomData<fn() -> M>,
}

impl<M: Measure::Value> Clone for Qty<M> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<M: Measure::Value> Copy for Qty<M> {}

impl<M: Measure::Value> PartialEq for Qty<M> {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

impl<M: Measure::Value> fmt::Debug for Qty<M> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Qty").field(&self.value).finish()
    }
}

impl<M: Measure::Value> Qty<M> {
    /// Build a quantity.
    pub fn new(value: f64) -> Self {
        Self {
            value,
            _unit: PhantomData,
        }
    }

    /// The numeric value.
    pub fn value(self) -> f64 {
        self.value
    }
}

impl<M: Measure::Value> Add for Qty<M> {
    type Output = Self;

    fn add(self, rhs: Self) -> Self::Output {
        Qty::new(self.value + rhs.value)
    }
}

impl<M: Measure::Value> Sub for Qty<M> {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self::Output {
        Qty::new(self.value - rhs.value)
    }
}

impl<M: Measure::Value> Mul<f64> for Qty<M> {
    type Output = Self;

    fn mul(self, rhs: f64) -> Self::Output {
        Qty::new(self.value * rhs)
    }
}

impl<M: Measure::Value> Mul<Qty<M>> for f64 {
    type Output = Qty<M>;

    fn mul(self, rhs: Qty<M>) -> Self::Output {
        Qty::new(self * rhs.value)
    }
}

impl<M: Measure::Value> PartialOrd for Qty<M> {
    fn partial_cmp(&self, other: &Self) -> Option<core::cmp::Ordering> {
        self.value.partial_cmp(&other.value)
    }
}

impl<M: Measure::Value> core::iter::Sum for Qty<M> {
    fn sum<I: Iterator<Item = Self>>(iter: I) -> Self {
        iter.fold(Qty::new(0.0), Add::add)
    }
}

impl<'a, M: Measure::Value> core::iter::Sum<&'a Qty<M>> for Qty<M> {
    fn sum<I: Iterator<Item = &'a Qty<M>>>(iter: I) -> Self {
        iter.fold(Qty::new(0.0), |acc, item| acc + *item)
    }
}

/// Money stored as an integer number of minor units.
///
/// Adding different currencies fails to compile:
/// ```compile_fail
/// use du_t3_ds_u5_units_ledger::{Currency, Money};
/// let _ = Money::<Currency::USD>::new(100) + Money::<Currency::EUR>::new(100);
/// ```
#[repr(transparent)]
pub struct Money<C: Currency::Value> {
    minor: i64,
    _currency: PhantomData<fn() -> C>,
}

impl<C: Currency::Value> Clone for Money<C> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<C: Currency::Value> Copy for Money<C> {}

impl<C: Currency::Value> PartialEq for Money<C> {
    fn eq(&self, other: &Self) -> bool {
        self.minor == other.minor
    }
}

impl<C: Currency::Value> Eq for Money<C> {}

impl<C: Currency::Value> fmt::Debug for Money<C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Money").field(&self.minor).finish()
    }
}

impl<C: Currency::Value> Money<C> {
    /// Build a money amount from minor units.
    pub fn new(minor: i64) -> Self {
        Self {
            minor,
            _currency: PhantomData,
        }
    }

    /// The amount in minor units.
    pub fn minor(self) -> i64 {
        self.minor
    }

    /// Convert to another currency using `rate`.
    pub fn convert<To: Currency::Value>(self, rate: FxRate<C, To>) -> Money<To> {
        Money::new((self.minor as f64 * rate.rate).round() as i64)
    }
}

impl<C: Currency::Value> Add for Money<C> {
    type Output = Self;

    fn add(self, rhs: Self) -> Self::Output {
        Money::new(self.minor + rhs.minor)
    }
}

impl<C: Currency::Value> Sub for Money<C> {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self::Output {
        Money::new(self.minor - rhs.minor)
    }
}

impl<C: Currency::Value> Mul<f64> for Money<C> {
    type Output = Self;

    fn mul(self, rhs: f64) -> Self::Output {
        Money::new((self.minor as f64 * rhs).round() as i64)
    }
}

impl<C: Currency::Value> Mul<Money<C>> for f64 {
    type Output = Money<C>;

    fn mul(self, rhs: Money<C>) -> Self::Output {
        Money::new((self * rhs.minor as f64).round() as i64)
    }
}

impl<C: Currency::Value> PartialOrd for Money<C> {
    fn partial_cmp(&self, other: &Self) -> Option<core::cmp::Ordering> {
        self.minor.partial_cmp(&other.minor)
    }
}

impl<C: Currency::Value> core::iter::Sum for Money<C> {
    fn sum<I: Iterator<Item = Self>>(iter: I) -> Self {
        iter.fold(Money::new(0), Add::add)
    }
}

impl<'a, C: Currency::Value> core::iter::Sum<&'a Money<C>> for Money<C> {
    fn sum<I: Iterator<Item = &'a Money<C>>>(iter: I) -> Self {
        iter.fold(Money::new(0), |acc, item| acc + *item)
    }
}

/// A foreign-exchange rate from `From` to `To`.
///
/// Converting with a rate for the wrong currency pair fails to compile:
/// ```compile_fail
/// use du_t3_ds_u5_units_ledger::{Currency, FxRate, Money};
/// let usd = Money::<Currency::USD>::new(100);
/// let rate = FxRate::<Currency::EUR, Currency::USD>::new(1.1);
/// let _ = usd.convert(rate);
/// ```
pub struct FxRate<From: Currency::Value, To: Currency::Value> {
    rate: f64,
    _currencies: PhantomData<fn() -> (From, To)>,
}

impl<From: Currency::Value, To: Currency::Value> Clone for FxRate<From, To> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<From: Currency::Value, To: Currency::Value> Copy for FxRate<From, To> {}

impl<From: Currency::Value, To: Currency::Value> PartialEq for FxRate<From, To> {
    fn eq(&self, other: &Self) -> bool {
        self.rate == other.rate
    }
}

impl<From: Currency::Value, To: Currency::Value> fmt::Debug for FxRate<From, To> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("FxRate").field(&self.rate).finish()
    }
}

impl<From: Currency::Value, To: Currency::Value> FxRate<From, To> {
    /// Build a rate.
    pub fn new(rate: f64) -> Self {
        Self {
            rate,
            _currencies: PhantomData,
        }
    }

    /// The numeric exchange rate.
    pub fn rate(self) -> f64 {
        self.rate
    }
}

du_t3::program! {
    use zenum TOption;
    use zstruct UnitInfo;
    use zstruct CurrencyInfo;
    use zfn MulUnit;
    use zfn TOption::{IsSome as _, UnwrapOr as _};
    use zfn UnitInfoFor;
    use zfn CurrencyInfoFor;

    impl<A: Measure::Value, B: Measure::Value> Mul<Qty<B>> for Qty<A>
    where
        MulUnit<A, B>: TOption::Value<Measure::AsType>,
        Eval<MulUnit<A, B>>: TOption::Value<Measure::AsType>,
        TOption::IsSome<Measure::AsType, MulUnit<A, B>>: TBool::Value,
        TOption::IsSome<Measure::AsType, MulUnit<A, B>> := TBool::True,
        TOption::UnwrapOr<Measure::AsType, MulUnit<A, B>, Measure::Meter>: OfType<Measure::AsType>,
        Eval<TOption::UnwrapOr<Measure::AsType, MulUnit<A, B>, Measure::Meter>>: Measure::Value,
    {
        type Output = Qty<
            Eval<TOption::UnwrapOr<Measure::AsType, MulUnit<A, B>, Measure::Meter>>,
        >;

        fn mul(self, rhs: Qty<B>) -> Self::Output {
            Qty::new(self.value * rhs.value)
        }
    }

    impl<M: Measure::Value> fmt::Display for Qty<M>
    where
        UnitInfoFor<M>: UnitInfo::Value,
        Eval<UnitInfoFor<M>>: UnitInfo::Value,
    {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            write!(
                f,
                "{:.2} {}",
                self.value,
                <Eval<UnitInfoFor<M>> as UnitInfo::Value>::SYMBOL
            )
        }
    }

    impl<C: Currency::Value> fmt::Display for Money<C>
    where
        CurrencyInfoFor<C>: CurrencyInfo::Value,
        Eval<CurrencyInfoFor<C>>: CurrencyInfo::Value,
    {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            let sign = if self.minor < 0 { "-" } else { "" };
            let abs = self.minor.abs();
            write!(
                f,
                "{}{}{}.{:02}",
                sign,
                <Eval<CurrencyInfoFor<C>> as CurrencyInfo::Value>::SYMBOL,
                abs / 100,
                abs % 100
            )
        }
    }
}