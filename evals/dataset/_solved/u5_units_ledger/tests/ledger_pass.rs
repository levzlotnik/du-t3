//! Runtime tests for units and currencies.

use du_t3_ds_u5_units_ledger::*;

#[test]
fn unit_arithmetic_and_aggregation() {
    let speed = Qty::<Measure::MeterPerSecond>::new(3.0);
    let elapsed = Qty::<Measure::Second>::new(2.0);
    let distance: Qty<Measure::Meter> = speed * elapsed;
    assert_eq!(distance.value(), 6.0);

    let width = Qty::<Measure::Meter>::new(2.0);
    let height = Qty::<Measure::Meter>::new(3.0);
    let area: Qty<Measure::SquareMeter> = width * height;
    assert_eq!(area.value(), 6.0);

    let total: Qty<Measure::Meter> = vec![
        Qty::<Measure::Meter>::new(1.0),
        Qty::<Measure::Meter>::new(2.5),
        Qty::<Measure::Meter>::new(0.5),
    ]
    .into_iter()
    .sum();
    assert_eq!(total.value(), 4.0);

    let borrowed_total: Qty<Measure::Meter> = vec![
        Qty::<Measure::Meter>::new(1.0),
        Qty::<Measure::Meter>::new(2.0),
    ]
    .iter()
    .sum();
    assert_eq!(borrowed_total.value(), 3.0);

    assert!(Qty::<Measure::Meter>::new(1.0) < Qty::<Measure::Meter>::new(2.0));
    assert_eq!(format!("{}", Qty::<Measure::Meter>::new(1.5)), "1.50 m");
}

#[test]
fn currency_conversion_and_aggregation() {
    let usd = Money::<Currency::USD>::new(1_000);
    let rate = FxRate::<Currency::USD, Currency::EUR>::new(0.9);
    assert_eq!(rate.rate(), 0.9);
    let eur: Money<Currency::EUR> = usd.convert(rate);
    assert_eq!(eur.minor(), 900);
    assert_eq!(format!("{}", eur), "€9.00");

    let total: Money<Currency::USD> = vec![
        Money::<Currency::USD>::new(100),
        Money::<Currency::USD>::new(250),
    ]
    .into_iter()
    .sum();
    assert_eq!(total.minor(), 350);
    assert!(Money::<Currency::USD>::new(100) < Money::<Currency::USD>::new(200));
}