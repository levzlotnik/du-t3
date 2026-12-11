//! Stack-depth-verified bytecode compiler and virtual machine, where
//! `du_t3::program!` turns the stack discipline of an instruction sequence
//! into a type index that rustc's trait solver checks before a single
//! instruction runs.
//!
//! The crate pairs a *type-level* instruction grammar with a live stack VM:
//!
//! * [`Instr`] is an ATB-indexed `zenum` whose two indices are the operand
//!   stack depth before (`Before`) and after (`After`) each instruction. `Nop`,
//!   `Push`, `Pop`, `Dup`, `Swap`, `Add`, and `Mul` fix those depths, and
//!   `Seq<A, B>` composes only when `B` enters exactly where `A` exits.
//! * `Instr::OpCount` counts the primitive instructions of a program and
//!   `Instr::IsBalanced` proves that it leaves the stack at its entry depth.
//! * [`Executable`] is a stateful `zstruct` describing a runnable program, with
//!   the auto-emitted `Executable::Data` and `Executable::AsDynTrait` views.
//! * [`Chunk`] wraps an executable and composes only depth-compatible programs
//!   through [`Chunk::then`]. [`Chunk::eval_closed`] exists only for programs
//!   that consume nothing and leave exactly one value, while
//!   [`Chunk::eval_from`] checks its runtime stack bounds against the indices.
//!
//! # A complete computation
//!
//! ```
//! use du_t3::std::TNat;
//! use du_t3_example_bytecode::Chunk;
//!
//! type Zero = TNat::Zero;
//! type One = TNat::lit!(1);
//!
//! let chunk = Chunk::push::<Zero>(3)
//!     .then(Chunk::push::<One>(4))
//!     .then(Chunk::add::<Zero>())
//!     .named("sum");
//! assert_eq!(chunk.eval_closed(), 7);
//! assert_eq!(chunk.disassembly(), "sum: push 3; push 4; add");
//! ```
//!
//! # Compile-time stack checking
//!
//! A stack underflow is rejected before the program is built: `Add` consumes
//! two values, so it cannot follow a single `Push`:
//!
//! ```compile_fail
//! use du_t3::std::TNat;
//! use du_t3_example_bytecode::Chunk;
//!
//! let _ = Chunk::push::<TNat::Zero>(1).then(Chunk::add::<TNat::Zero>());
//! ```
//!
//! A closed expression must leave exactly one value, so a program with two
//! pushes has no `eval_closed` method at all:
//!
//! ```compile_fail
//! use du_t3::std::TNat;
//! use du_t3_example_bytecode::Chunk;
//!
//! let _ = Chunk::push::<TNat::Zero>(1)
//!     .then(Chunk::push::<TNat::lit!(1)>(2))
//!     .eval_closed();
//! ```
//!
//! `Pop` needs one value on the stack, so it cannot follow a `Nop` that
//! requires the empty stack:
//!
//! ```compile_fail
//! use du_t3::std::TNat;
//! use du_t3_example_bytecode::Chunk;
//!
//! let _ = Chunk::nop::<TNat::Zero>().then(Chunk::pop::<TNat::Zero>());
//! ```

du_t3::setup!();
use du_t3::std::*;

/// A runtime bytecode operation executed by the stack machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    /// Pushes an immediate value onto the operand stack.
    Push(i64),
    /// Discards the top of the operand stack.
    Pop,
    /// Duplicates the top of the operand stack.
    Dup,
    /// Swaps the top two operand stack values.
    Swap,
    /// Adds the top two values, replacing them with their sum.
    Add,
    /// Multiplies the top two values, replacing them with their product.
    Mul,
}

du_t3::program! {
    /// Bytecode instructions indexed by the operand stack depth before (`Before`)
    /// and after (`After`) execution.
    ///
    /// `Seq<A, B>` only forms when `B` enters at `A`'s exit depth, so every
    /// composed program carries its own stack contract in its type.
    zenum Instr: <Before: TNat::AsTrait, After: TNat::AsTrait> -> Type {
        Nop<D: TNat::AsTrait> => Instr::AsTrait<Before = D, After = D>,
        Push<D: TNat::AsTrait> => Instr::AsTrait<Before = D, After = TNat::Succ<D>>,
        Pop<D: TNat::AsTrait> => Instr::AsTrait<Before = TNat::Succ<D>, After = D>,
        Dup<D: TNat::AsTrait> => Instr::AsTrait<
            Before = TNat::Succ<D>,
            After = TNat::Succ<TNat::Succ<D>>,
        >,
        Swap<D: TNat::AsTrait> => Instr::AsTrait<
            Before = TNat::Succ<TNat::Succ<D>>,
            After = TNat::Succ<TNat::Succ<D>>,
        >,
        Add<D: TNat::AsTrait> => Instr::AsTrait<
            Before = TNat::Succ<TNat::Succ<D>>,
            After = TNat::Succ<D>,
        >,
        Mul<D: TNat::AsTrait> => Instr::AsTrait<
            Before = TNat::Succ<TNat::Succ<D>>,
            After = TNat::Succ<D>,
        >,
        Seq<A: Instr::AsTrait, B: Instr::AsTrait<Before = A::After>> =>
            Instr::AsTrait<Before = A::Before, After = B::After>,
    }

    impl Instr {
        /// The number of primitive instructions the receiver executes.
        zfn OpCount<Self>: TNat::AsTrait {
            use Instr::intro::*;
            match Self as Instr::AsTrait<
                Before: TNat::AsTrait = Self::Before,
                After: TNat::AsTrait = Self::After,
            > {
                Nop<D: TNat::AsTrait> => TNat::Zero,
                Push<D: TNat::AsTrait> => TNat::lit!(1),
                Pop<D: TNat::AsTrait> => TNat::lit!(1),
                Dup<D: TNat::AsTrait> => TNat::lit!(1),
                Swap<D: TNat::AsTrait> => TNat::lit!(1),
                Add<D: TNat::AsTrait> => TNat::lit!(1),
                Mul<D: TNat::AsTrait> => TNat::lit!(1),
                Seq<A: Instr::AsTrait, B: Instr::AsTrait<Before = A::After>> =>
                    TNat::Add::Call<OpCount::Call<A>, OpCount::Call<B>>,
            }
        }

        /// Whether the receiver leaves the stack at its entry depth.
        zfn IsBalanced<Self>: TBool::AsTrait {
            TNat::EqNat::Call<Self::Before, Self::After>
        }
    }

    /// A runnable program together with its compile-time stack contract.
    zstruct Executable<Code: Instr::AsTrait> {
        /// The runtime operations in execution order.
        fn ops(&self) -> &[Op];
        /// A human-readable name for the program.
        fn name(&self) -> &'static str;
        /// The program name followed by its ops, inherited by every witness.
        fn disassembly(&self) -> String {
            format!("{}: {}", self.name(), crate::format_ops(self.ops()))
        }
    }
}

/// The canonical [`Executable`] witness behind a [`Chunk`].
pub struct OpBuf {
    /// The program name shown by `disassembly`.
    name: &'static str,
    /// The runtime operations in execution order.
    ops: Vec<Op>,
}

impl<Code: Instr::AsTrait> Executable::Interface<Code> for OpBuf {
    fn ops(&self) -> &[Op] {
        self.ops.as_slice()
    }

    fn name(&self) -> &'static str {
        self.name
    }
}

/// A second [`Executable`] witness used to demonstrate heterogeneous
/// [`Executable::AsDynTrait`] inspection.
pub struct AuditBuf {
    /// The program name shown by `disassembly`.
    name: &'static str,
    /// The runtime operations in execution order.
    ops: Vec<Op>,
}

impl AuditBuf {
    /// Wraps `name` and `ops` into an inspectable executable witness.
    pub fn new(name: &'static str, ops: Vec<Op>) -> Self {
        Self { name, ops }
    }
}

impl<Code: Instr::AsTrait> Executable::Interface<Code> for AuditBuf {
    fn ops(&self) -> &[Op] {
        self.ops.as_slice()
    }

    fn name(&self) -> &'static str {
        self.name
    }
}

/// A typed, runnable sequence of runtime [`Op`]s.
///
/// The type parameter `Code` is the [`Instr`] grammar term that records the
/// chunk's stack contract, so only depth-compatible chunks attach through
/// [`Chunk::then`].
pub struct Chunk<Code: Instr::AsTrait>(Executable::Data<Code, OpBuf>);

/// The runtime instruction constructors.
///
/// They hang off a concrete `Chunk` type so that `Chunk::push::<D>(value)`
/// resolves without naming a receiver; the returned chunk carries the real
/// grammar term that records its stack contract.
impl Chunk<Instr::Nop<TNat::Zero>> {
    /// A no-op requiring and leaving `D` stack values.
    pub fn nop<D: TNat::AsTrait>() -> Chunk<Instr::Nop<D>> {
        Chunk(Executable::Data::new(OpBuf {
            name: "nop",
            ops: Vec::new(),
        }))
    }

    /// A push of `value` that grows the stack by one.
    pub fn push<D: TNat::AsTrait>(value: i64) -> Chunk<Instr::Push<D>> {
        Chunk(Executable::Data::new(OpBuf {
            name: "push",
            ops: vec![Op::Push(value)],
        }))
    }

    /// A pop that discards one stack value.
    pub fn pop<D: TNat::AsTrait>() -> Chunk<Instr::Pop<D>> {
        Chunk(Executable::Data::new(OpBuf {
            name: "pop",
            ops: vec![Op::Pop],
        }))
    }

    /// A duplicate of the top stack value.
    pub fn dup<D: TNat::AsTrait>() -> Chunk<Instr::Dup<D>> {
        Chunk(Executable::Data::new(OpBuf {
            name: "dup",
            ops: vec![Op::Dup],
        }))
    }

    /// A swap of the top two stack values.
    pub fn swap<D: TNat::AsTrait>() -> Chunk<Instr::Swap<D>> {
        Chunk(Executable::Data::new(OpBuf {
            name: "swap",
            ops: vec![Op::Swap],
        }))
    }

    /// An addition of the top two stack values.
    pub fn add<D: TNat::AsTrait>() -> Chunk<Instr::Add<D>> {
        Chunk(Executable::Data::new(OpBuf {
            name: "add",
            ops: vec![Op::Add],
        }))
    }

    /// A multiplication of the top two stack values.
    pub fn mul<D: TNat::AsTrait>() -> Chunk<Instr::Mul<D>> {
        Chunk(Executable::Data::new(OpBuf {
            name: "mul",
            ops: vec![Op::Mul],
        }))
    }
}

impl<Code: Instr::AsTrait> Chunk<Code> {
    /// Appends `next`, which must enter at this chunk's exit depth.
    pub fn then<B: Instr::AsTrait<Before = Code::After>>(
        self,
        next: Chunk<B>,
    ) -> Chunk<Instr::Seq<Code, B>> {
        let mut ops = self.ops().to_vec();
        ops.extend_from_slice(next.ops());
        Chunk(Executable::Data::new(OpBuf { name: "seq", ops }))
    }

    /// Renames the chunk for disassembly.
    pub fn named(mut self, name: &'static str) -> Self {
        self.0.as_inner_mut().name = name;
        self
    }

    /// The runtime operations in execution order.
    pub fn ops(&self) -> &[Op] {
        self.0.as_inner().ops.as_slice()
    }

    /// The program name followed by its ops.
    pub fn disassembly(&self) -> String {
        <Executable::Data<Code, OpBuf> as Executable::AsTrait<Code>>::disassembly(&self.0)
    }

    /// A trait-object view over this chunk.
    pub fn as_dyn(&self) -> &dyn Executable::AsDynTrait<Code> {
        &self.0
    }
}

impl<Code: Instr::AsTrait<Before = TNat::Zero, After = TNat::lit!(1)>> Chunk<Code> {
    /// Executes a closed program and returns its single result.
    ///
    /// The type indices prove that the program starts from the empty stack and
    /// leaves exactly one value, so no runtime stack accounting is needed.
    pub fn eval_closed(&self) -> i64 {
        let stack = run_ops(self.ops(), Vec::new())
            .unwrap_or_else(|message| panic!("verified chunk failed at runtime: {message}"));
        let mut values = stack.into_iter();
        let value = values
            .next()
            .expect("verified closed chunk leaves exactly one value");
        assert!(
            values.next().is_none(),
            "verified closed chunk leaves exactly one value"
        );
        value
    }
}

impl<Code: Instr::AsTrait> Chunk<Code>
where
    Code::Before: TNat::Reify,
    Code::After: TNat::Reify,
{
    /// Executes the chunk from `init`, checking the runtime stack against the
    /// compile-time input and output depths.
    pub fn eval_from(&self, init: &[i64]) -> Result<Vec<i64>, String> {
        let expected = TNat::to_usize::<Code::Before>();
        if init.len() != expected {
            return Err(format!(
                "expected {expected} initial stack values, but got {}",
                init.len()
            ));
        }
        let stack = run_ops(self.ops(), init.to_vec())?;
        let produced = TNat::to_usize::<Code::After>();
        if stack.len() != produced {
            return Err(format!(
                "expected {produced} result stack values, but got {}",
                stack.len()
            ));
        }
        Ok(stack)
    }
}

/// Renders the disassembly of every executable in a heterogeneous slice.
pub fn inspect_executables<Code: Instr::AsTrait>(
    items: &[&dyn Executable::AsDynTrait<Code>],
) -> Vec<String> {
    items.iter().map(|item| item.disassembly()).collect()
}

/// Renders `ops` as a single human-readable line.
pub fn format_ops(ops: &[Op]) -> String {
    ops.iter().map(op_text).collect::<Vec<String>>().join("; ")
}

/// Renders one runtime operation.
fn op_text(op: &Op) -> String {
    match *op {
        Op::Push(value) => format!("push {value}"),
        Op::Pop => String::from("pop"),
        Op::Dup => String::from("dup"),
        Op::Swap => String::from("swap"),
        Op::Add => String::from("add"),
        Op::Mul => String::from("mul"),
    }
}

/// Executes `ops` against `stack`, reporting any stack underflow.
fn run_ops(ops: &[Op], mut stack: Vec<i64>) -> Result<Vec<i64>, String> {
    for op in ops {
        match *op {
            Op::Push(value) => stack.push(value),
            Op::Pop => {
                stack
                    .pop()
                    .ok_or_else(|| String::from("pop on an empty stack"))?;
            }
            Op::Dup => {
                let top = *stack
                    .last()
                    .ok_or_else(|| String::from("dup on an empty stack"))?;
                stack.push(top);
            }
            Op::Swap => {
                if stack.len() < 2 {
                    return Err(String::from("swap needs two stack values"));
                }
                let len = stack.len();
                stack.swap(len - 1, len - 2);
            }
            Op::Add => {
                let (left, right) = pop_two(&mut stack, "add")?;
                stack.push(left + right);
            }
            Op::Mul => {
                let (left, right) = pop_two(&mut stack, "mul")?;
                stack.push(left * right);
            }
        }
    }
    Ok(stack)
}

/// Pops the two operands of a binary operation, left operand first.
fn pop_two(stack: &mut Vec<i64>, op: &str) -> Result<(i64, i64), String> {
    let right = stack
        .pop()
        .ok_or_else(|| format!("{op} on a stack with fewer than two values"))?;
    let left = stack
        .pop()
        .ok_or_else(|| format!("{op} on a stack with fewer than two values"))?;
    Ok((left, right))
}
