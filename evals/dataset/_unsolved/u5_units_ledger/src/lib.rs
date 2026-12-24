//! Compile-time units-of-measure and multi-currency ledger.
//!
//! Task: implement the ordinary Rust operator/conversion traits for [`Qty`]
//! and [`Money`] (`Add`, `Sub`, `Mul`, `Display`, `PartialOrd`, iterator
//! aggregation) using the provided `du_t3::program!` `zfn`s, keep them
//! zero-overhead, and author `compile_fail` doctests for unit/currency
//! mismatches.

use core::marker::PhantomData;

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

/// A quantity measured in unit `M`.
#[repr(transparent)]
pub struct Qty<M: Measure::Value> {
    value: f64,
    _unit: PhantomData<fn() -> M>,
}

impl<M: Measure::Value> Qty<M> {
    /// Build a quantity.
    pub fn new(value: f64) -> Self {
        todo!("store the value with its unit phantom")
    }

    /// The numeric value.
    pub fn value(self) -> f64 {
        todo!("return the numeric value")
    }
}

/// Money stored as an integer number of minor units.
#[repr(transparent)]
pub struct Money<C: Currency::Value> {
    minor: i64,
    _currency: PhantomData<fn() -> C>,
}

impl<C: Currency::Value> Money<C> {
    /// Build a money amount from minor units.
    pub fn new(minor: i64) -> Self {
        todo!("store the minor units with the currency phantom")
    }

    /// The amount in minor units.
    pub fn minor(self) -> i64 {
        todo!("return the minor units")
    }

    /// Convert to another currency using `rate`.
    pub fn convert<To: Currency::Value>(self, rate: FxRate<C, To>) -> Money<To> {
        todo!("multiply by the rate and round to minor units")
    }
}

/// A foreign-exchange rate from `From` to `To`.
pub struct FxRate<From: Currency::Value, To: Currency::Value> {
    rate: f64,
    _currencies: PhantomData<fn() -> (From, To)>,
}

impl<From: Currency::Value, To: Currency::Value> FxRate<From, To> {
    /// Build a rate.
    pub fn new(rate: f64) -> Self {
        todo!("store the rate with the currency phantoms")
    }

    /// The numeric exchange rate.
    pub fn rate(self) -> f64 {
        todo!("return the numeric rate")
    }
}