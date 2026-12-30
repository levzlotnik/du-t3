# Runtime Interop, Lifetimes & `AsDynTrait`

Compile-time type-level invariants in `du-t3` erase at runtime, while still letting you hold owned state, borrowed `'a` references, dynamic dispatch (`dyn`), and ordinary Rust types and traits.

---

## 1. Stateful `zstruct` Records (`Data<..., I>`)

Every `zstruct Dom<Params...>` emits a transparent wrapper newtype:

```rust
pub struct Data<Params..., I: Interface<Params...>>(pub I, PhantomData<...>);
```

- When `I` is a zero-sized type (ZST), `Data<..., I>` is **0 bytes**.
- When `I` holds runtime state (`Vec<f32>`, `&'a str`, `NonNull<...>`), `Data<..., I>` has the **exact same size and memory layout as `I`**.
- `Data` automatically provides `Data::new(inner: I) -> Self` (a `const fn`), `Data::into_inner(self) -> I`, `as_inner(&self) -> &I`, `as_inner_mut(&mut self) -> &mut I`, `Deref<Target = I>`, and `DerefMut`.

### Calling `zstruct` Methods

Methods declared on a `zstruct` (including defaults) work on `Dom::Data` values and through `&dyn Dom::AsDynTrait`. Three call styles cover everything:

<div class="dtt-flow" data-preset="record"
  data-titles="zstruct SliceView|impl Interface|Data & &dyn AsDynTrait"
  data-legend="1:Lifetime & index|2:Required methods|3:Default describe()|4:AsDynTrait in scope">

```rust,pane-surface
du_t3::program! {
    zstruct SliceView/*[1*/<'a, N: TNat::Value>/*]*/ {
        /*[2*/fn as_slice(&self) -> &'a [u8];
        fn tag(&self) -> &'a str;/*]*/

        /*[3*/fn describe(&self) -> String {
            format!("{}:{}", self.tag(), self.as_slice().len())
        }/*]*/
    }
}
```

```rust,pane-rust
pub struct BorrowedPacket<'a> {
    tag: &'a str,
    bytes: &'a [u8],
}

impl/*[1*/<'a, N: TNat::Value>/*]*/ SliceView::Interface/*[1*/<'a, N>/*]*/
    for BorrowedPacket<'a>
{
    /*[2*/fn as_slice(&self) -> &'a [u8] { self.bytes }
    fn tag(&self) -> &'a str { self.tag }/*]*/
    // `describe` is inherited from the zstruct default.
}
```

```rust,pane-rust
pub fn inspect_packet/*[1*/<'a, N: TNat::Value>/*]*/(
    pkt: &SliceView::Data/*[1*/<'a, N, BorrowedPacket<'a>>/*]*/,
) -> (&'a str, usize) {
    /*[4*/use SliceView::AsDynTrait as _;/*]*/
    (/*[2*/pkt.tag(), pkt.as_slice().len()/*]*/)
}

let pkt = BorrowedPacket { tag: "hdr", bytes: &[1, 2, 3] };
let view: SliceView::Data<'_, TNat::Zero, BorrowedPacket<'_>> =
    SliceView::Data::new(pkt);
assert_eq!(inspect_packet(&view), ("hdr", 3));
/*[4*/use SliceView::AsDynTrait as _;/*]*/
assert_eq!(/*[3*/view.describe()/*]*/, "hdr:3");
let erased: &dyn SliceView::AsDynTrait<'_, TNat::Zero> = &view;
```

</div>

Three rules to remember:

1. **`&self` / `&mut self` methods on `Data`**: bring `Dom::AsDynTrait` into scope (`use Dom::AsDynTrait as _;`). Method resolution then resolves every dyn-compatible method (including default methods) through `Data`'s blanket `AsDynTrait` impl. For non-dyn-compatible generic or by-value `self` methods (`h.consume()`, `h.tagged::<u8>()`), bring `Dom::Value` into scope (`use Dom::Value as _;`).
2. **Receiverless methods**: call through `Dom::Value`, e.g. `<H as Handler::Value>::kind()`.
3. **Plain field access** works through `Deref` (`h.hits += 1`) because `Data` derefs to `I`.

Because `SliceView::Data<'a, N, BorrowedPacket<'a>>` is an ordinary Rust struct carrying `'a`, `rustc`'s borrow checker enforces all lifetime rules verbatim.

---

## 2. Stateful `zenum` Values (Inductive Runtime Structures)

When a runtime container's shape itself is inductive (such as a schema-indexed database row or a length-indexed cell chain), put runtime fields directly on `zenum` constructors instead of boxing elements into `Vec<Box<dyn ...>>`:

```rust,compiles
du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    /// A runtime linked list of `u32` cells indexed by exact length `N`.
    zenum Cells: <N: TNat::Value> -> Type {
        /// The empty cell chain (stays a ZST unit struct).
        Nil => Cells::Value<N = TNat::Zero>,

        /// One `u32` cell followed by the rest of the chain.
        More<K: TNat::Value, Rest: Cells::Value<N = K>> {
            value: u32,
            rest: Rest,
        } => Cells::Value<N = TNat::Succ<K>>,
    }
}

#[test]
fn stateful_zenum_fields_and_new() {
    // Constructing a 2-cell chain inline on the stack (the index `K`
    // is pinned by turbofish; container builders like the registry's `row!`
    // macro pin it from the expected row type instead):
    let cells = Cells::More::<TNat::Succ<TNat::Zero>, _>::new(
        7,
        Cells::More::<TNat::Zero, _>::new(9, Cells::Nil),
    );
    assert_eq!(cells.value, 7);
    assert_eq!(cells.rest.value, 9);
}
```

Every stateful constructor gets a generated **`pub fn new(...) -> Self`** that handles its private `PhantomData` field, and all declared fields are `pub` for direct field access (`cells.value`, `cells.rest`). This is how `Row` and `Columns` are built in [`examples/registry`](../03-patterns-and-examples/example-registry.md) (via its `row![]` builder macro).

---

## 3. Automatic Object-Safe `AsDynTrait`

For every `zstruct Dom<'a..., Params...>`, `du_t3::program!` automatically inspects all `fn` items, collects every **dyn-compatible** method (`&self` / `&mut self` without generic method parameters or by-value `Self` outside the receiver), and emits:

```rust
pub trait AsDynTrait<'a..., Params...> { /* dyn-compatible methods */ }
impl<'a..., Params..., T: Value<'a..., Params...>> AsDynTrait<'a..., Params...> for T { ... }
```

Because of that blanket impl, every `Dom::Value` witness coerces to `&dyn Dom::AsDynTrait<...>` directly, without extra glue traits or heap-allocated wrappers.

Methods that reference **non-GAT associated types** (`Self::Assoc`) are also included on `AsDynTrait`: the referenced non-GAT `type Assoc` items are re-declared on `AsDynTrait` (dropping any bound or `where` clause that mentions bare `Self` or a GAT, while keeping dyn-safe bounds like `Debug`), so callers can erase with `&dyn Dom::AsDynTrait<..., Assoc = ConcreteTy>`. Methods mentioning bare `Self` or GAT applications (`Self::Gat<...>`) remain excluded from `AsDynTrait`.

### Example A — Uniform Erased View Over Typed Column Buffers (`examples/registry`)

In `examples/registry`, each column stores a homogeneous `Vec<CellOf<C>>` (`Vec<i64>`, `Vec<Option<f32>>`, `Vec<String>`, `Vec<bool>`) inside `ColumnView::Data<ColumnBuf<C>>`. Every column automatically coerces to `&dyn ColumnView::AsDynTrait`, so heterogeneous inspection is a single iterator pass:

```rust,compiles
du_t3::setup!();

du_t3::program! {
    zstruct ColumnView {
        fn col_name(&self) -> &'static str;
        fn kind_tag(&self) -> &'static str;
        fn is_nullable(&self) -> bool;
        fn row_count(&self) -> usize;
        fn format_cell(&self, row: usize) -> Option<String>;

        /// Default methods are dyn-compatible too, so `summary` lands in
        /// `AsDynTrait` automatically:
        fn summary(&self) -> String {
            format!(
                "{}:{} (nullable={}, rows={})",
                self.col_name(),
                self.kind_tag(),
                self.is_nullable(),
                self.row_count(),
            )
        }
    }
}

/// Heterogeneous inspection works on `&dyn ColumnView::AsDynTrait`:
pub fn print_columns(views: &[&dyn ColumnView::AsDynTrait]) -> Vec<String> {
    views.iter().map(|v| v.summary()).collect()
}
```

(`examples/registry/src/table.rs` does this in `TableRegistry::describe_schema`, visiting every column through `&dyn ColumnView::AsDynTrait` and calling the inherited `summary()`.)

### Example B — Owned & Borrowed Tensor Storage Behind One `dyn` View (`examples/tensor`)

In `examples/tensor`, `Tensor::as_dyn(&self) -> &dyn BufferStorage::AsDynTrait<BufLen>` erases whether a tensor owns a `Buffer<BufLen, f32>` or borrows a `BufferRef<'a, BufLen, f32>`, while **keeping the compile-time capacity `BufLen` in the trait type**:

```rust
// From examples/tensor/src/lib.rs:
//   storage: &dyn BufferStorage::AsDynTrait<N>,
//   assert_eq!(storage_at(a.as_dyn(), safe_idx!(4 below 6)), 5.0);
```

Non-dyn-compatible methods (generic methods or by-value `self` methods) remain callable on `Dom::Data` while being excluded from `Dom::AsDynTrait`.

---

## 4. First-Class Lifetimes (`'a`)

Lifetimes are first-class parameters across `zenum`, `zstruct`, `decl zfn`, `zfn`, `impl<'a, ...> zenum|zstruct Dom<'a, ...>`, and attachments, always ordered **before** type parameters. The `SliceView<'a, N>` example in section 1 exercises the full loop: `zstruct SliceView<'a, N: TNat::Value>`, `impl<'a, N: TNat::Value> SliceView::Interface<'a, N> for BorrowedPacket<'a>`, and `SliceView::Data<'a, N, BorrowedPacket<'a>>` as an ordinary borrow-carrying Rust struct. For another end-to-end example (including `Box<dyn Borrowed::AsDynTrait<'a>>` and lifetime-parameterized `zenum` / `zfn` definitions), see `crates/du-t3-corpus/src/lifetimes.rs` (`Borrowed::Data::new(StrRef(s))`).

---

## 5. Runtime Reification (`Reify` and Pure-`zstruct` Carriers)

### Option A — Standard Library `const` `Reify` Helpers

| Domain | Reification Helper | Runtime Result |
|---|---|---|
| `TBool` | `TBool::to_bool::<B>()` / `<B as TBool::Reify>::VALUE` | `const bool` |
| `TNat` | `TNat::to_usize::<N>()` / `<N as TNat::Reify>::VALUE` | `const usize` |
| `TOrdering` | `TOrdering::to_ordering::<O>()` / `<O as TOrdering::Reify>::VALUE` | `const core::cmp::Ordering` |
| `TFin` | `TFin::to_usize::<I>()`, `TFin::bound::<I>()` | `const usize` |
| `TVec` | `TNat::to_usize::<V::N>()` | `const usize` |

### Option B — Pure-`zstruct` Reification (`examples/tensor`)

You can project any custom type-level value into runtime constants without writing a plain Rust `trait`: define a small `zstruct` carrier and a `zfn` returning inline struct literals (this is the real `examples/tensor/src/size.rs` `USize` bridge):

<div class="dtt-flow" data-preset="interop"
  data-titles="program! (USize + NatToUSize)|Plain-Rust nat_usize|Inside-program! equivalent"
  data-legend="1:zstruct carrier|2:Expr vs Value bound|3:Const projection">

```rust,pane-surface
du_t3::program! {
    /*[1*/zstruct USize {
        const SIZE: usize;
    }/*]*/

    zfn NatToUSize<N: TNat::Value>: USize::Value {
        use TNat::intro::*;
        match N {
            Zero => USize::Value { const SIZE: usize = 0; },
            Succ<K: TNat::Value> => {
                let Prev: USize::Value = NatToUSize<K>;
                USize::Value {
                    const SIZE: usize =
                        1 + /*[3*/<Prev as USize::Value>::SIZE/*]*/;
                }
            },
        }
    }
}
```

```rust,pane-rust
// Outside `du_t3::program!`, bound by `USize::Expr`:
#[inline]
pub fn nat_usize<N>() -> usize
where
    N: TNat::Value,
    /*[2*/NatToUSize<N>: USize::Expr,/*]*/
{
    /*[3*/<NatToUSize<N> as USize::Expr>::SIZE/*]*/
}

assert_eq!(nat_usize::<TNat::lit!(6)>(), 6);
```

```rust,pane-surface
du_t3::program! {
    extern NatToUSize is zfn;

    // Inside `du_t3::program!`, write `USize::Value`:
    #[inline]
    pub fn nat_usize_in<N>() -> usize
    where
        N: TNat::Value,
        /*[2*/NatToUSize<N>: USize::Value,/*]*/
    {
        /*[3*/<NatToUSize<N> as USize::Value>::SIZE/*]*/
    }
}
```

</div>

In plain Rust outside `du_t3::program!`, the bound `NatToUSize<N>: USize::Expr` is all a generic function needs to call `NatToUSize<N>` and project `<NatToUSize<N> as USize::Expr>::SIZE`. Inside `du_t3::program!`, write `NatToUSize<N>: USize::Value` and `<NatToUSize<N> as USize::Value>::SIZE` and the macro lowers both automatically (see [Functions & Compute Blocks](zfn.md#calling-a-zfn-the-four-handles)).

---

## 6. Mixing Ordinary Rust Types, Traits & Pass-Through Items

Parameters inside `du_t3::program!` accept ordinary Rust types (bounded or unbounded, such as `zfn KeepClone<T: Clone, ...>` or `zenum Tagged<K: core::fmt::Debug>`). `impl zenum|zstruct Dom { ... }` accepts pass-through Rust items (`pub trait`, `impl`, `pub fn`, `pub const`, `pub type`, `pub macro_rules!`) emitted straight into `pub mod Dom`, and top-level regular Rust `fn` / `impl` / `unsafe impl` items inside `du_t3::program!` rewrite `:=`, `Eval<L> = R`, `where ZfnApp: Dom::Value<...>`, and `<ZfnApp as Dom::Value>::item` automatically:

```rust,compiles
du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    zstruct Wrapper<T> {
        fn describe() -> &'static str;
    }

    zfn KeepClone<T: Clone, N: TNat::Value>: TNat::Value {
        N
    }
}

struct StringWrap;
impl Wrapper::Interface<String> for StringWrap {
    fn describe() -> &'static str { "String wrapper" }
}

#[test]
fn ordinary_rust_types_interop_with_dtt() {
    assert_eq!(
        <Wrapper::Data<String, StringWrap> as Wrapper::Value<String>>::describe(),
        "String wrapper",
    );
    assert_defeq::<KeepClone<String, TNat::lit!(5)>, TNat::lit!(5)>();
}
```

---

## 7. Runtime Typestate Handles (Indexed Impls & Equality Gates)

A runtime handle such as `Tx<'a, Mode, Depth>` carries its state in type parameters bounded by `Dom::Value`. Two rules keep the typestate sound:

1. **Index-changing operations live in an impl on the indexed form.** Do not simulate a state transition with a boolean gate: the return type would still mention the old index. Putting `rollback_savepoint` on `impl<'a, M: TxMode::Value, D: TNat::Value> Tx<'a, M, TNat::Succ<D>>` means the method is absent at `TNat::Zero`, so misuse is an ordinary Rust method-resolution error (and a `compile_fail` doctest).
2. **Never write `D: IsDefEq<T>` directly on a `Value`-typed parameter in plain Rust.** `D: TNat::Value` already pins the canonical normal form of `D`; adding `D: IsDefEq<TNat::Zero>` demands a second, conflicting equality and `rustc` reports `E0284` on the `TNat::Value` bound (caught clearly by `cargo-du-t3`). Use one of three clean encodings instead:
   - **Inside `du_t3::program!`:** write `where D := TNat::Zero` (auto-flipped when the RHS is concrete or an expression) or `where TNat::EqNat<D, TNat::Zero> := TBool::True`.
   - **Specialized `impl` head:** `impl<'a, M: TxMode::Value> Tx<'a, M, TNat::Zero> { pub fn commit(self) { ... } }`.
   - **Plain Rust outside `du_t3::program!`:** flip to `TNat::Zero: IsDefEq<D>` or gate with a boolean `zfn` application (`TNat::EqNat<D, TNat::Zero>: IsDefEq<TBool::True>`).

Here is a complete, compiling `Tx` typestate exercising both rules:

<div class="dtt-flow" data-preset="interop"
  data-titles="Tx impl|Valid / rejected calls"
  data-legend="1:Depth = Zero|2:savepoint increments|3:rollback requires Succ<D>|4:commit checks EqNat == True">

```rust,pane-rust
du_t3::program! {
    zenum TxMode { ReadOnly, ReadWrite }
}

pub struct Tx<'a, M: TxMode::Value, D: TNat::Value> {
    log: &'a mut Vec<&'static str>,
    _state: core::marker::PhantomData<(M, D)>,
}

impl<'a, M: TxMode::Value> Tx<'a, M, /*[1*/TNat::Zero/*]*/> {
    pub fn begin(log: &'a mut Vec<&'static str>) -> Self {
        log.push("begin");
        Self { log, _state: core::marker::PhantomData }
    }
}

impl<'a, M: TxMode::Value, D: TNat::Value> Tx<'a, M, D> {
    /*[2*/pub fn savepoint(self) -> Tx<'a, M, TNat::Succ<D>> {
        self.log.push("savepoint");
        Tx { log: self.log, _state: core::marker::PhantomData }
    }/*]*/

    /*[4*/pub fn commit(self)
    where
        TNat::EqNat<D, TNat::Zero>: IsDefEq<TBool::True>,
    {
        self.log.push("commit");
    }/*]*/
}

impl<'a, M: TxMode::Value, D: TNat::Value>
    Tx<'a, M, /*[3*/TNat::Succ<D>/*]*/>
{
    pub fn rollback_savepoint(self) -> Tx<'a, M, D> {
        self.log.push("rollback");
        Tx { log: self.log, _state: core::marker::PhantomData }
    }
}
```

```rust,pane-rust
let mut log = Vec::new();
let tx = Tx::<TxMode::ReadWrite, /*[1*/TNat::Zero/*]*/>::begin(&mut log);

// `savepoint` advances depth 0 -> 1:
/*[2*/let sp = tx.savepoint();/*]*/

// Rejected: depth is 1, not 0 (`EqNat<1, 0> != True`):
/*[4*/// sp.commit();/*]*/

// `rollback_savepoint` only exists on `Succ<D>` (1 -> 0):
/*[3*/let tx = sp.rollback_savepoint();/*]*/
/*[4*/tx.commit();/*]*/

assert_eq!(log, vec!["begin", "savepoint", "rollback", "commit"]);
```

</div>

---

## Common Mistakes & Compiler Outputs

### Mistake 1 — Calling Non-Dyn-Compatible Methods Through `&dyn AsDynTrait`

<div class="dtt-flow" data-preset="why"
  data-titles="Code|cargo du-t3 / cargo check"
  data-legend="1:dyn receiver|2:Generic method|3:By-value self">

```rust,pane-surface
fn use_dyn(h: /*[1*/&dyn Handler::AsDynTrait/*]*/) {
    /*[2*/h.tagged::<u8>()/*]*/;
    /*[3*/h.consume()/*]*/;
}
```

```text,pane-dtt
error[E0599]: no method named `/*[2*/tagged/*]*/` found for reference `/*[1*/&dyn Handler::AsDynTrait/*]*/` in the current scope
  --> src/lib.rs:12:7
   |
12 |     /*[2*/h.tagged::<u8>()/*]*/;
   |       ^^^^^^ method not found in `/*[1*/&dyn Handler::AsDynTrait/*]*/`
   |
   = help: items from traits can only be used if the trait is implemented and in scope
   = note: the following traits define an item `/*[2*/tagged/*]*/`, perhaps you need to implement one of them:
           candidate #1: `Handler::Value`
           candidate #2: `Handler::intro::Interface`

error[E0599]: no method named `/*[3*/consume/*]*/` found for reference `/*[1*/&dyn Handler::AsDynTrait/*]*/` in the current scope
  --> src/lib.rs:13:7
   |
13 |     /*[3*/h.consume()/*]*/;
   |       ^^^^^^^ method not found in `/*[1*/&dyn Handler::AsDynTrait/*]*/`
   |
   = help: items from traits can only be used if the trait is implemented and in scope
   = note: the following traits define an item `/*[3*/consume/*]*/`, perhaps you need to implement one of them:
           candidate #1: `Handler::Value`
           candidate #2: `Handler::intro::Interface`
           candidate #3: `std::io::BufRead`
```

```text,pane-rustc,alt
error[E0599]: no method named `/*[2*/tagged/*]*/` found for reference `/*[1*/&dyn Handler::AsDynTrait/*]*/` in the current scope
  --> src/lib.rs:12:7
   |
12 |     /*[2*/h.tagged::<u8>()/*]*/;
   |       ^^^^^^ method not found in `/*[1*/&dyn Handler::AsDynTrait/*]*/`
   |
   = help: items from traits can only be used if the trait is implemented and in scope
   = note: the following traits define an item `/*[2*/tagged/*]*/`, perhaps you need to implement one of them:
           candidate #1: `Handler::Value`
           candidate #2: `Handler::intro::Interface`

error[E0599]: no method named `/*[3*/consume/*]*/` found for reference `/*[1*/&dyn Handler::AsDynTrait/*]*/` in the current scope
  --> src/lib.rs:13:7
   |
13 |     /*[3*/h.consume()/*]*/;
   |       ^^^^^^^ method not found in `/*[1*/&dyn Handler::AsDynTrait/*]*/`
   |
   = help: items from traits can only be used if the trait is implemented and in scope
   = note: the following traits define an item `/*[3*/consume/*]*/`, perhaps you need to implement one of them:
           candidate #1: `Handler::Value`
           candidate #2: `Handler::intro::Interface`
           candidate #3: `BufRead`
```

</div>

Plain-Rust method-resolution errors (`E0599`) pass straight through from `rustc` unchanged.

**Fix**: call `&self` / `&mut self` methods through `&dyn Handler::AsDynTrait`, or accept `H: Handler::Data<...>` / a concrete witness when you need generic or `self`-consuming methods.

### Mistake 2 — Forgetting the Record Trait in Scope

<div class="dtt-flow" data-preset="why"
  data-titles="Broken / Fixed|cargo du-t3 / cargo check"
  data-legend="1:Method call|2:Trait import">

```rust,pane-surface
fn inspect(pkt: &SliceView::Data<'_, TNat::Zero, BorrowedPacket<'_>>) -> usize {
    /*[1*/pkt.as_slice()/*]*/.len()
}
```

```rust,pane-surface,alt
fn inspect(pkt: &SliceView::Data<'_, TNat::Zero, BorrowedPacket<'_>>) -> usize {
    /*[2*/use SliceView::AsDynTrait as _;/*]*/
    /*[1*/pkt.as_slice()/*]*/.len()
}
```

```text,pane-dtt
error[E0599]: no method named `as_slice` found for reference `&Data<'_, Zero, BorrowedPacket<'_>>` in the current scope
  --> src/lib.rs:26:9
   |
26 |     /*[1*/pkt.as_slice()/*]*/.len()
   |         ^^^^^^^^ method not found in `&Data<'_, Zero, BorrowedPacket<'_>>`
   |
   = help: items from traits can only be used if the trait is in scope
   = note: the full name for the type has been written to 'target/debug/deps/rt_m2-600cb09a8111e5a7.long-type-7395411375159805359.txt'
   = note: consider using `--verbose` to print the full type name to the console
help: one of the expressions' fields has a method of the same name
   |
26 |     pkt.0.bytes.as_slice().len()
   |         ++++++++
help: one of the expressions' fields has a method of the same name
   |
26 |     pkt.bytes.as_slice().len()
   |         ++++++
help: the following traits which provide `as_slice` are implemented but not in scope; perhaps you want to import one of them
   |
 1 + /*[2*/use crate::SliceView::AsDynTrait;/*]*/
   |
 1 + use crate::SliceView::Value;
   |
```

```text,pane-rustc,alt
error[E0599]: no method named `as_slice` found for reference `&Data<'_, Zero, BorrowedPacket<'_>>` in the current scope
  --> src/lib.rs:26:9
   |
26 |     /*[1*/pkt.as_slice()/*]*/.len()
   |         ^^^^^^^^ method not found in `&Data<'_, Zero, BorrowedPacket<'_>>`
   |
   = help: items from traits can only be used if the trait is in scope
   = note: the full name for the type has been written to 'target/debug/deps/rt_m2-399402dfbfe904a1.long-type-9036298478187624600.txt'
   = note: consider using `--verbose` to print the full type name to the console
help: one of the expressions' fields has a method of the same name
   |
26 |     pkt.0.bytes.as_slice().len()
   |         ++++++++
help: one of the expressions' fields has a method of the same name
   |
26 |     pkt.bytes.as_slice().len()
   |         ++++++
help: the following traits which provide `as_slice` are implemented but not in scope; perhaps you want to import one of them
   |
 1 + /*[2*/use crate::SliceView::AsDynTrait;/*]*/
   |
 1 + use crate::SliceView::Value;
   |
```

</div>

Plain-Rust method-resolution errors (`E0599`) pass straight through from `rustc` unchanged.

### Mistake 3 — Escaping a Short-Lived Borrow Into `'static`

<div class="dtt-flow" data-preset="why"
  data-titles="Broken / Fixed|cargo du-t3 / cargo check"
  data-legend="1:Required lifetime|2:Borrowed args|3:Escaping call">

```rust,pane-surface
fn needs_static(_: SliceView::Data</*[1*/'static/*]*/, TNat::Zero, BorrowedPacket</*[1*/'static/*]*/>>) {}

fn short(/*[2*/tag: &str, bytes: &[u8]/*]*/) {
    /*[3*/needs_static(SliceView::Data::new(BorrowedPacket { tag, bytes }))/*]*/;
}
```

```rust,pane-surface,alt
fn needs_borrowed<'a>(_: SliceView::Data</*[1*/'a/*]*/, TNat::Zero, BorrowedPacket</*[1*/'a/*]*/>>) {}

fn short(/*[2*/tag: &str, bytes: &[u8]/*]*/) {
    /*[3*/needs_borrowed(SliceView::Data::new(BorrowedPacket { tag, bytes }))/*]*/;
}
```

```text,pane-dtt
error[E0521]: borrowed data escapes outside of function
  --> src/lib.rs:28:5
   |
27 | pub fn short(/*[2*/tag: &str, bytes: &[u8]/*]*/) {
   |              ---  - let's call the lifetime of this reference `'1`
   |              |
   |              `tag` is a reference that is only valid in the function body
28 |     /*[3*/needs_static(SliceView::Data::new(BorrowedPacket { tag, bytes }))/*]*/;
   |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
   |     |
   |     `tag` escapes the function body here
   |     argument requires that `'1` must outlive `/*[1*/'static/*]*/`

error[E0521]: borrowed data escapes outside of function
  --> src/lib.rs:28:5
   |
27 | pub fn short(/*[2*/tag: &str, bytes: &[u8]/*]*/) {
   |                         -----  - let's call the lifetime of this reference `'2`
   |                         |
   |                         `bytes` is a reference that is only valid in the function body
28 |     /*[3*/needs_static(SliceView::Data::new(BorrowedPacket { tag, bytes }))/*]*/;
   |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
   |     |
   |     `bytes` escapes the function body here
   |     argument requires that `'2` must outlive `/*[1*/'static/*]*/`
```

```text,pane-rustc,alt
error[E0521]: borrowed data escapes outside of function
  --> src/lib.rs:28:5
   |
27 | pub fn short(/*[2*/tag: &str, bytes: &[u8]/*]*/) {
   |              ---  - let's call the lifetime of this reference `'1`
   |              |
   |              `tag` is a reference that is only valid in the function body
28 |     /*[3*/needs_static(SliceView::Data::new(BorrowedPacket { tag, bytes }))/*]*/;
   |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
   |     |
   |     `tag` escapes the function body here
   |     argument requires that `'1` must outlive `/*[1*/'static/*]*/`

error[E0521]: borrowed data escapes outside of function
  --> src/lib.rs:28:5
   |
27 | pub fn short(/*[2*/tag: &str, bytes: &[u8]/*]*/) {
   |                         -----  - let's call the lifetime of this reference `'2`
   |                         |
   |                         `bytes` is a reference that is only valid in the function body
28 |     /*[3*/needs_static(SliceView::Data::new(BorrowedPacket { tag, bytes }))/*]*/;
   |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
   |     |
   |     `bytes` escapes the function body here
   |     argument requires that `'2` must outlive `/*[1*/'static/*]*/`
```

</div>

Plain-Rust borrow-checker errors (`E0521`) pass straight through from `rustc` unchanged.

Parameterize the callee over `'a` or pass `'static` slices.
