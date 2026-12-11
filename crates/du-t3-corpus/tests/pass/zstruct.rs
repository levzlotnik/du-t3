//! Stateful `zstruct` runtime methods, zero-sized carriers, and heterogeneous
//! `AsDynTrait` erasure.

use du_t3_corpus::*;
use crate::common::*;

/// A stateful runtime handler: it overrides `label`, provides its required
/// methods, and inherits the default `describe` and `tagged` bodies.
struct Counter {
    hits: usize,
    id: usize,
}

impl Handler::Interface for Counter {
    const ID: usize = 42;

    fn kind() -> &'static str {
        "counter"
    }

    fn bump(&mut self, by: usize) -> usize {
        self.hits += by;
        self.hits
    }

    fn consume(self) -> usize {
        self.hits
    }

    fn label(&self) -> String {
        format!("counter-{}", self.id)
    }
}

/// A handler witness holding non-trivial runtime state (`Vec<u8>` and
/// `String`), exercising `Data` as an owned buffer.
struct Recorder {
    bytes: std::vec::Vec<u8>,
    name: String,
}

impl Handler::Interface for Recorder {
    const ID: usize = 9;

    fn kind() -> &'static str {
        "recorder"
    }

    fn bump(&mut self, by: usize) -> usize {
        self.bytes.push(by as u8);
        let _ = self.name.len();
        self.bytes.len()
    }

    fn consume(self) -> usize {
        self.bytes.len() + self.name.len()
    }
}

/// A second handler witness that inherits every default method body.
struct Echo;

impl Handler::Interface for Echo {
    const ID: usize = 7;

    fn kind() -> &'static str {
        "echo"
    }

    fn bump(&mut self, _by: usize) -> usize {
        0
    }

    fn consume(self) -> usize {
        0
    }
}

/// A zero-sized carrier for `Config`, to check the zero-overhead claim.
struct ZstConfig;

impl Config::Interface for ZstConfig {
    type Tag = Mode::Safe;
    const MAX_RETRIES: usize = 0;

    fn label() -> &'static str {
        "zst"
    }
}

#[test]
fn stateful_zstruct_runtime_methods() {
    use Handler::AsTrait as _;

    type H = Handler::Data<Counter>;
    let mut h = H::new(Counter { hits: 0, id: 7 });

    assert_eq!(h.describe(), "a handler");
    assert_eq!(h.label(), "counter-7");
    assert_eq!(h.bump(3), 3);
    assert_eq!(h.bump(2), 5);
    assert_eq!(h.hits, 5);
    h.hits += 1;
    assert_eq!(h.as_inner().hits, 6);

    *h.as_inner_mut() = Counter { hits: 10, id: 8 };
    assert_eq!(h.label(), "counter-8");
    assert_eq!(<H as Handler::AsTrait>::kind(), "counter");
    assert_eq!(h.tagged::<u8>(), 0);

    let taken = H::new(Counter { hits: 4, id: 1 });
    assert_eq!(taken.consume(), 4);

    let resettable = H::new(Counter { hits: 1, id: 3 });
    assert_eq!(resettable.reset(2), 3);

    let inner = h.into_inner();
    assert_eq!(inner.hits, 10);

    type R = Handler::Data<Recorder>;
    let mut r = R::new(Recorder {
        bytes: std::vec::Vec::new(),
        name: String::from("rec"),
    });
    assert_eq!(r.bump(4), 1);
    assert_eq!(r.bump(5), 2);
    assert_eq!(r.bytes, vec![4, 5]);
    assert_eq!(r.name, "rec");
    assert_eq!(r.consume(), 5);
}

#[test]
fn zero_sized_zstruct_carrier_is_zero_overhead() {
    type Z = Config::Data<ZstConfig>;
    assert_eq!(core::mem::size_of::<Z>(), 0);
    assert_eq!(core::mem::size_of::<NatPair>(), 0);
    let z = Z::new(ZstConfig);
    assert_eq!(core::mem::size_of_val(&z), 0);
    assert_eq!(<Z as Config::AsTrait>::label(), "zst");
    assert_eq!(<Z as Config::AsTrait>::MAX_RETRIES, 0);
    let _inner: ZstConfig = z.into_inner();
}

#[test]
fn heterogeneous_runtime_erasure() {
    let a: Box<dyn Handler::AsDynTrait> = Box::new(Handler::Data::new(Counter { hits: 0, id: 1 }));
    let b: Box<dyn Handler::AsDynTrait> = Box::new(Handler::Data::new(Echo));

    let mut handlers: std::vec::Vec<Box<dyn Handler::AsDynTrait>> = vec![a, b];
    assert_eq!(handlers[0].describe(), "a handler");
    assert_eq!(handlers[0].label(), "counter-1");
    assert_eq!(handlers[1].label(), "handler-7");
    assert_eq!(handlers[0].bump(2), 2);
    assert_eq!(handlers[0].bump(3), 5);

    let borrowed: &dyn Handler::AsDynTrait = handlers[0].as_ref();
    assert_eq!(borrowed.label(), "counter-1");

    handlers.push(Box::new(Handler::Data::new(Counter { hits: 9, id: 2 })));
    assert_eq!(handlers[2].label(), "counter-2");
}
