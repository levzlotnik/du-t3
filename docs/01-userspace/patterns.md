# Practical DTT Patterns

Because `du-t3` compiles straight into stable Rust traits, it shines when pairing **sealed type-level invariants** with **plain, zero-overhead runtime Rust data**. Below are four proven patterns taken directly from the workspace showcases under [`../../examples/`](../../examples/).

---

## Pattern 1 — Shape-Checked Numerics (`examples/tensor`)

Pair a type-level list of dimensions `S: TList::AsTrait<TNat::AsType>` with a flat `Vec<f32>` buffer:

1. Compute shape invariants in `du_t3::program!` (`Numel<S>`, `Rank<S>`, `ShapeEq<A, B>`).
2. Gate zero-copy runtime operations with `IsDefEq` in plain Rust `where` clauses:
   ```rust
   pub fn reshape<S2>(self) -> DenseTensor<S2>
   where
       S2: TList::AsTrait<TNat::AsType>,
       Numel::App<S>: IsDefEq<Numel::App<S2>>,
   ```
3. Express matrix multiplication with shared inner dimension `K`:
   ```rust
   pub fn matmul<M, K, N>(
       a: &DenseTensor<Shape2<M, K>>,
       b: &DenseTensor<Shape2<K, N>>,
   ) -> DenseTensor<Shape2<M, N>>
   ```
4. Reify `TNat::to_usize::<Numel::Call<S>>()` once at construction time (`DenseTensor::zeros`, `from_vec`) — all subsequent `add`, `reshape`, `transpose`, and `matmul` calls carry **zero runtime shape checks**.

```rust
/// Works: `[2, 3]` and `[3, 2]` both have `Numel == 6`.
let a = DenseTensor::<Shape2<Two, Three>>::from_vec(vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0]).unwrap();
let reshaped: DenseTensor<Shape2<Three, Two>> = a.reshape::<Shape2<Three, Two>>();

/// Does NOT compile (`E0271`): `[2, 3]` has 6 elements, `[2, 4]` has 8.
let bad: DenseTensor<Shape2<Two, Four>> = reshaped.reshape::<Shape2<Two, Four>>();

/// Does NOT compile (`E0308`): inner dimensions `Three` vs `Four` disagree.
let bad_mul = matmul(&a_2x3, &b_4x2);
```

---

## Pattern 2 — Multi-Index Protocol Typestates (`examples/protocol`)

Encode both lifecycle **phase** and **flow-control credits** in a two-index GADT `State: <P: Phase::AsTrait, Credits: TNat::AsTrait> -> Type`:

```rust
zenum State: <P: Phase::AsTrait, Credits: TNat::AsTrait> -> Type {
    Init => State::AsTrait<P = Phase::Handshake, Credits = TNat::Zero>,
    Ready<C: TNat::AsTrait> => State::AsTrait<P = Phase::Open, Credits = C>,
    Closing<C: TNat::AsTrait> => State::AsTrait<P = Phase::Draining, Credits = C>,
    Done => State::AsTrait<P = Phase::Closed, Credits = TNat::Zero>,
}
```

- `Conn<'a, State::Init>` only exposes `authenticate::<Credits>(...) -> Result<Conn<'a, State::Ready<Credits>>, ...>`.
- `send_frame` is implemented **only** on `Conn<'a, State::Ready<TNat::Succ<K>>>` and returns `Conn<'a, State::Ready<K>>` — sending with `0` credits or after `begin_drain()` is a compile-time error.
- Borrowing the peer name (`&'a str`) flows cleanly through `zstruct Transport<'a, S: State::AsTrait>`.

```rust
/// Works: authenticate with 1 credit, send 1 frame, drain, close, read transcript.
let transcript = Conn::connect("peer.example")
    .authenticate::<TNat::lit!(1)>("alice").unwrap()
    .send_frame("hello")
    .begin_drain()
    .flush_and_close()
    .into_transcript();

/// Does NOT compile (`E0599`): `Ready<Zero>` has no `send_frame` method.
let conn = Conn::connect("peer.example").authenticate::<TNat::Zero>("alice").unwrap();
let _ = conn.send_frame("no credits left");
```

---

## Pattern 3 — Stack-Depth-Verified DSLs & Bytecode (`examples/bytecode`)

Index an instruction AST by entry depth `In` and exit depth `Out`:

```rust
zenum Instr: <In: TNat::AsTrait, Out: TNat::AsTrait> -> Type {
    Nop<D: TNat::AsTrait> => Instr::AsTrait<In = D, Out = D>,
    Push<D: TNat::AsTrait> => Instr::AsTrait<In = D, Out = TNat::Succ<D>>,
    Add<D: TNat::AsTrait> => Instr::AsTrait<In = TNat::Succ<TNat::Succ<D>>, Out = TNat::Succ<D>>,
    Seq<
        A: Instr::AsTrait,
        B: Instr::AsTrait<In = A::Out>,
    > => Instr::AsTrait<In = A::In, Out = B::Out>,
}
```

- Sequential composition `Chunk::then` enforces `B::In == A::Out` automatically through `Instr::Seq`.
- `Chunk::eval_closed(&self) -> i64` exists **only** when `Code: Instr::AsTrait<In = TNat::Zero, Out = TNat::lit!(1)>`, guaranteeing stack underflow is impossible and exactly one result remains on the stack.

```rust
/// Works: pushes 3 and 4 (depth 0 -> 1 -> 2), then `add` (depth 2 -> 1).
let chunk = Chunk::push::<TNat::Zero>(3)
    .then(Chunk::push::<TNat::lit!(1)>(4))
    .then(Chunk::add::<TNat::Zero>());
assert_eq!(chunk.eval_closed(), 7);

/// Does NOT compile: stack underflow (`Add` needs 2 values, only 1 pushed).
let _ = Chunk::push::<TNat::Zero>(1).then(Chunk::add::<TNat::Zero>());

/// Does NOT compile: leaves 2 values on the stack, so `eval_closed` does not exist.
let _ = Chunk::push::<TNat::Zero>(1).then(Chunk::push::<TNat::lit!(1)>(2)).eval_closed();
```

---

## Pattern 4 — Heterogeneous Schema-Indexed Containers (`examples/registry`)

Combine a `zstruct` schema element (`ColSpec`) with `TVec<ColSpec::AsType, N>`, `TFin`, and `AsDynTrait`:

1. Define each column schema as a concrete `ColSpec::Interface` witness (`IdCol`, `ScoreCol`, `NameCol`, `ActiveCol`).
2. Assemble the table schema as `type FourColumnSchema = TVec::lit![ColSpec::AsType; ColSpec::Data<IdCol>, ...];`.
3. Compute `RowWidth<S>` and `NullableCount<S>` at compile time via recursion on `TVec`.
4. Store live runtime column buffers in `Vec<Box<dyn ColSpec::AsDynTrait>>` and index them safely via:
   ```rust
   pub fn column<I: TFin::AsTrait<N = S::N> + TFin::Reify>(&self) -> &dyn ColSpec::AsDynTrait {
       &*self.columns[TFin::to_usize::<I>()]
   }
   ```
   Out-of-bounds indices like `TFin::lit!(3 below 4)` on a 3-column table are rejected at compile time:

```rust
/// Works: index `1 below 4` matches `FourColumnSchema`'s length `4`.
let table = TableRegistry::<FourColumnSchema>::new();
let _ = table.column::<TFin::lit!(1 below 4)>();

/// Does NOT compile (`E0271`): `ThreeColumnSchema` has length 3, not 4.
let small = TableRegistry::<ThreeColumnSchema>::new();
let _ = small.column::<TFin::lit!(3 below 4)>();
```

---

## Pattern 5 — Explicit Typeclass Dictionaries (No `zclass` Needed)

Following Lean 4's kernel discipline, `du-t3` does not add a separate `zclass` construct. Model typeclasses as ordinary `zstruct` records passed explicitly as arguments (optionally paired with a plain Rust trait on `T` when you want canonical Rust coherence lookup).
