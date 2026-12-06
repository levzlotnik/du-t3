# Userspace Guide — Applications, Typestates & Environments

This guide shows how to use `zenum`, `zstruct`, `decl zfn`, and `zfn` in a real
Rust application crate: crate setup, compile-time typestate machines,
trait-level environments combining `zenum`s inside `zstruct`s, runtime
dispatch, and cross-crate extensibility.

---

## 1. Crate Setup

Any crate using `du_t3::program!` needs a single dependency (`du-t3`) and one
line — `du_t3::setup!();` — which imports the kernel prelude (`Type`,
`InferType`, `TypeCheck`, `AssertEq`, `Unit`, `Void`, and `Dtt`):

```rust
du_t3::setup!();
```

Every emitted module carries its own lint allowances
(`#[allow(non_snake_case, non_camel_case_types, type_alias_bounds)]`), so
PascalCase DTT module names and checked type-alias bounds compile warning-free
with **no crate-level `#![allow(...)]`**.

Because `du_t3::program!` is purely local and syntactic, you can freely split
domains and functions across multiple `du_t3::program! { ... }` blocks, multiple
modules, or multiple crates — name resolution ties everything together through
standard Rust `use` imports. The one exception is module attachment: an
`impl Dom { ... }` block (associated `zfn`s with `Self`, attached macros,
pass-through items) must sit in the same `program!` block as the `zenum` /
`zstruct` it extends, and its items are then reached through the domain
(`Nat::Add::Call<...>`, `Nat::lit!(4)`).

---

## 2. Example 1 — Compile-Time Typestate Machine

A `zenum` models protocol states, a `zfn` models state transitions (or computes
capabilities from the current state), and a zero-cost `PhantomData<S>` wrapper
enforces valid transitions at compile time:

```rust
use core::marker::PhantomData;

du_t3::setup!();

du_t3::program! {
    zenum ConnState {
        Disconnected,
        Connected,
        Authenticated,
    }

    zenum CanQuery {
        Denied,
        Allowed,
    }

    zfn QueryPermission<S: ConnState::AsTrait>: CanQuery::AsTrait {
        use ConnState::*;
        match S as ConnState::AsTrait {
            Disconnected => CanQuery::Denied,
            Connected => CanQuery::Denied,
            Authenticated => CanQuery::Allowed,
        }
    }
}

/// Zero-overhead connection handle indexed by a sealed `ConnState`.
pub struct Connection<S: ConnState::AsTrait> {
    endpoint: String,
    _state: PhantomData<S>,
}

impl Connection<ConnState::Disconnected> {
    pub fn new(endpoint: impl Into<String>) -> Self {
        Self { endpoint: endpoint.into(), _state: PhantomData }
    }

    pub fn connect(self) -> Connection<ConnState::Connected> {
        Connection { endpoint: self.endpoint, _state: PhantomData }
    }
}

impl Connection<ConnState::Connected> {
    pub fn authenticate(self, _token: &str) -> Connection<ConnState::Authenticated> {
        Connection { endpoint: self.endpoint, _state: PhantomData }
    }
}

/// Generic method guarded by a type-level DTT computation (`AssertEq`).
impl<S: ConnState::AsTrait> Connection<S>
where
    QueryPermission::Body: QueryPermission::Eval<S>,
    QueryPermission::Call<S>: AssertEq<CanQuery::Allowed>,
{
    pub fn execute_query(&self, sql: &str) -> String {
        format!("[{}] {}", self.endpoint, sql)
    }
}
```

- Calling `conn.execute_query("SELECT 1")` on `Connection<ConnState::Connected>`
  fails to compile (`E0277`: `CanQuery::Denied` does not satisfy
  `AssertEq<CanQuery::Allowed>`).
- Calling it on `Connection<ConnState::Authenticated>` compiles cleanly with
  zero runtime overhead.
- Because `ConnState::Gate` is sealed, no external crate can invent a fake
  `ConnState` to bypass authentication.

---

## 3. Example 2 — Trait-Level Environments & Configs (`zenum` inside `zstruct`)

Embedding `zenum` tags inside a `zstruct` alongside runtime `const` and `fn`
items lets you keep configuration decisions at the type level while exposing
zero-cost runtime values:

```rust
du_t3::program! {
    zenum Mode {
        Fast,
        Safe,
    }

    zenum Durability {
        MemoryOnly,
        WriteAheadLog,
    }

    /// Environment record combining two `zenum` tags with runtime constants
    /// and functions.
    zstruct EnvConfig {
        type ExecMode: Mode::AsTrait;
        type Store: Durability::AsTrait;
        const MAX_RETRIES: usize;
        const TIMEOUT_MS: u64;
        fn label() -> &'static str;
    }

    /// Derive a full `EnvConfig` from a single `Mode`.
    zfn BuildEnv<M: Mode::AsTrait>: EnvConfig::AsTrait {
        use Mode::*;
        match M as Mode::AsTrait {
            Fast => EnvConfig::AsTrait {
                type ExecMode = Fast;
                type Store = Durability::MemoryOnly;
                const MAX_RETRIES: usize = 0;
                const TIMEOUT_MS: u64 = 50;
                fn label() -> &'static str { "fast-ephemeral" }
            },
            Safe => EnvConfig::AsTrait {
                type ExecMode = Safe;
                type Store = Durability::WriteAheadLog;
                const MAX_RETRIES: usize = 3;
                const TIMEOUT_MS: u64 = 5_000;
                fn label() -> &'static str { "safe-durable" }
            },
        }
    }

    /// Match directly on a projected `zenum` field of an `EnvConfig`.
    zfn FlipEnvMode<C: EnvConfig::AsTrait>: Mode::AsTrait {
        use Mode::*;
        match EnvConfig::ExecMode<C> as Mode::AsTrait {
            Fast => Safe,
            Safe => Fast,
        }
    }
}
```

Using `EnvConfig` in normal Rust runtime code:

```rust
pub struct Service<C: EnvConfig::AsTrait> {
    _cfg: PhantomData<C>,
}

impl<C: EnvConfig::AsTrait> Service<C> {
    pub fn describe(&self) -> (&'static str, usize, u64) {
        (C::label(), C::MAX_RETRIES, C::TIMEOUT_MS)
    }
}

/// Concrete usage:
type SafeEnv = BuildEnv::Call<Mode::Safe>;
let svc: Service<SafeEnv> = Service { _cfg: PhantomData };
assert_eq!(svc.describe(), ("safe-durable", 3, 5_000));

/// Compile-time invariant check on the projected `zenum` field:
fn assert_defeq<L: AssertEq<R>, R>() {}
assert_defeq::<EnvConfig::Store<SafeEnv>, Durability::WriteAheadLog>();
assert_defeq::<FlipEnvMode::Call<SafeEnv>, Mode::Fast>();
```

Because `EnvConfig::AsTrait` carries both the type projections and the runtime
`const`/`fn` items, `Service<C>` monomorphizes directly to static constants and
inlined function calls with zero dynamic dispatch.

---

## 4. Example 3 — Schema-Driven Dispatch (`SchemaKind` → `Schema`)

You can pair a `zenum` discriminator with a `zstruct` holding ordinary Rust
trait-bounded types (storage engines, serializers, verifiers) and compute the
concrete implementation bundle at compile time:

```rust
pub trait StorageEngine {
    fn capacity_hint() -> usize;
}
pub struct SingleSlot;
impl StorageEngine for SingleSlot { fn capacity_hint() -> usize { 1 } }
pub struct HashBucket;
impl StorageEngine for HashBucket { fn capacity_hint() -> usize { 64 } }

du_t3::program! {
    zenum SchemaKind {
        Unique,
        Set,
    }

    zstruct Schema {
        type Kind: SchemaKind::AsTrait;
        type Engine: StorageEngine;
        fn describe() -> &'static str;
    }

    zfn ToSchema<K: SchemaKind::AsTrait>: Schema::AsTrait {
        use SchemaKind::*;
        match K as SchemaKind::AsTrait {
            Unique => Schema::AsTrait {
                type Kind = Unique;
                type Engine = SingleSlot;
                fn describe() -> &'static str { "SchemaKind::Unique" }
            },
            Set => Schema::AsTrait {
                type Kind = Set;
                type Engine = HashBucket;
                fn describe() -> &'static str { "SchemaKind::Set" }
            },
        }
    }
}

/// Userspace runtime consumer parameterized over any `Schema`:
pub fn print_schema_info<S: Schema::AsTrait>() -> (&'static str, usize) {
    (S::describe(), <S::Engine as StorageEngine>::capacity_hint())
}

// Call site:
type SetSchema = ToSchema::Call<SchemaKind::Set>;
assert_eq!(print_schema_info::<SetSchema>(), ("SchemaKind::Set", 64));
```

---

## 5. Example 4 — Cross-Crate Extensions & First-Class Functions

Using `decl zfn`, an upstream library crate can declare an open function
signature while downstream application crates plug in their own
implementations without violating Rust's orphan rules:

```rust
// --- In upstream crate `my_lib` ---
du_t3::program! {
    decl zfn ListBinOp<T: Type, L1: List::AsTrait<T>, L2: List::AsTrait<T>>: List::AsTrait<T>;

    zfn ApplyOp<
        T: Type,
        F: ListBinOp::AsTrait<T>,
        L1: List::AsTrait<T>,
        L2: List::AsTrait<T>,
    >: List::AsTrait<T> {
        ListBinOp::Apply<T, F, L1, L2>
    }
}

// --- In downstream crate `my_app` ---
du_t3::setup!();
use my_lib::*;

du_t3::program! {
    /// Orphan-safe in `my_app`: `RevConcat::Body` is local to `my_app`.
    zfn as ListBinOp RevConcat<T: Type, L1: List::AsTrait<T>, L2: List::AsTrait<T>>: List::AsTrait<T> {
        Concat::Call<T, L2, L1>
    }
}
```

First-class functions (`AsTerm`) can even be stored inside `zstruct` records
like `Pair` and projected out to call later:

```rust
struct OpPairWitness;
impl Pair::Interface<NatOp::AsType, NatOp::AsType> for OpPairWitness {
    type Fst = Double::AsTerm;
    type Snd = Inc::AsTerm;
}
type OpPair = Pair::Data<NatOp::AsType, NatOp::AsType, OpPairWitness>;

// Invoke the stored function directly:
type Result = NatOp::Apply<Pair::Fst<NatOp::AsType, NatOp::AsType, OpPair>, Two>;
// `Result` normalizes to `Four`.
```

---

## 6. Testing Invariants with `AssertEq`

Definitional equalities are checked purely at compile time:

```rust
fn assert_defeq<L: AssertEq<R>, R>() {}

/// Concrete equality test:
assert_defeq::<ApplyOp::Call<Nat::AsType, RevConcat::AsTerm<Nat::AsType>, List12, List34>, List3412>();

/// Abstract parametric identity (holds for ALL `T`, `L`):
fn check_concat_nil_left<T: Type, L: List::AsTrait<T>>()
where
    Concat::Call<T, List::Nil<T>, L>: AssertEq<L>,
{}
```

---

## 7. Stateful Records, `AsDynTrait`, and Runtime Reification

A `zstruct` is both a type-level record and a runtime handle: its carrier
`Dom::Data<..., I>` stores a real `I`, and a witness implements
`Dom::Interface` with ordinary Rust fields and methods. Construct the carrier
with `Data::new`, and use `Deref` / `DerefMut`, `as_inner`, `as_inner_mut`, or
`into_inner` to reach the value. A ZST witness keeps
`size_of::<Dom::Data<...>>() == 0`.

Instance methods (`&self`, `&mut self`, `self`) and default method bodies ride
the interface, and every `zstruct` emits an object-safe `Dom::AsDynTrait<...>`
covering its dyn-compatible methods:

```rust
use my_crate::Handler; // a downstream zstruct domain

struct Counter { hits: usize }
impl Handler::Interface for Counter {
    const ID: usize = 1;
    fn kind() -> &'static str { "counter" }
    fn bump(&mut self, by: usize) -> usize { self.hits += by; self.hits }
    fn consume(self) -> usize { self.hits }
}

let a: Box<dyn Handler::AsDynTrait> = Box::new(Handler::Data::new(Counter { hits: 0 }));
let b: Box<dyn Handler::AsDynTrait> = Box::new(Handler::Data::new(OtherHandler));
let handlers: Vec<Box<dyn Handler::AsDynTrait>> = vec![a, b];
for h in &handlers {
    let _ = h.describe();
}
```

Lifetime parameters make borrowed records and lifetime-scoped handles
first-class:

```rust
du_t3::program! {
    zstruct Borrowed<'a> {
        fn get(&self) -> &'a str;
    }
}

struct StrRef<'a>(&'a str);
impl<'a> Borrowed::Interface<'a> for StrRef<'a> {
    fn get(&self) -> &'a str { self.0 }
}

let owned = String::from("hello");
let h = Borrowed::Data::new(StrRef(owned.as_str()));
let dyn_h: &dyn Borrowed::AsDynTrait<'_> = &h;
assert_eq!(dyn_h.get(), "hello");
```

The standard library lifts compile-time terms to runtime constants without any
`elim` changes: `TNat::to_usize::<N>()`, `TBool::to_bool::<B>()`,
`TOrdering::to_ordering::<O>()`, and `TFin::to_usize::<I>()` /
`TFin::bound::<I>()` are `const fn`s over a per-domain `Reify` trait
(`N::VALUE`, `B::VALUE`, `O::VALUE`, `I::INDEX` / `I::BOUND`), so a vector's
length index reifies too: `TNat::to_usize::<<V as TVec::HasElim<T>>::N>()`.
