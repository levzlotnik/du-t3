//! Runtime and type-level integration tests for the stack-depth-verified
//! bytecode showcase. Uses only the `du-t3` facade plus the example crate
//! itself, and carries no crate-level lint allowances.

du_t3::setup!();
use du_t3::std::{TBool, TNat};
use du_t3_example_bytecode::*;

/// Definitional equality assertion helper.
fn assert_defeq<L: IsDefEq<R>, R: Eval>() {}

type Zero = TNat::Zero;
type One = TNat::lit!(1);
type Two = TNat::lit!(2);
type Three = TNat::lit!(3);
type Four = TNat::lit!(4);
type Five = TNat::lit!(5);

/// `3 + 4`: two pushes and an addition, leaving one value.
type AddThreeFour =
    Instr::Seq<Instr::Seq<Instr::Push<Zero>, Instr::Push<One>>, Instr::Add<Zero>>;

/// `(3 + 4) * 5`: the closed product program.
type Product = Instr::Seq<AddThreeFour, Instr::Seq<Instr::Push<One>, Instr::Mul<Zero>>>;

/// `7 * 7` through `dup` and `mul`.
type SquareSeven =
    Instr::Seq<Instr::Seq<Instr::Push<Zero>, Instr::Dup<Zero>>, Instr::Mul<Zero>>;

/// Push, push, swap, pop: a balanced two-to-one stack reordering.
type Reorder = Instr::Seq<
    Instr::Seq<Instr::Seq<Instr::Push<Zero>, Instr::Push<One>>, Instr::Swap<Zero>>,
    Instr::Pop<One>,
>;

/// `nop` at depth two, then add the two inputs.
type AddInputs = Instr::Seq<Instr::Nop<Two>, Instr::Add<Zero>>;

/// Push twice without consuming: unbalanced.
type Unbalanced = Instr::Seq<Instr::Push<Zero>, Instr::Push<One>>;

/// Push then pop: a balanced round trip that returns to depth zero.
type RoundTrip = Instr::Seq<Instr::Push<Zero>, Instr::Pop<Zero>>;

/// Duplicate then pop: balanced at its entry depth of one.
type DupThenPop = Instr::Seq<Instr::Dup<Zero>, Instr::Pop<One>>;

/// Swap then `nop` at depth two: balanced with no net stack effect.
type SwapNop = Instr::Seq<Instr::Swap<Zero>, Instr::Nop<Two>>;

#[test]
fn type_level_stack_algebra() {
    assert_defeq::<Instr::OpCount::Call<AddThreeFour>, Three>();
    assert_defeq::<Instr::OpCount::Call<Product>, Five>();
    assert_defeq::<Instr::OpCount::Call<SquareSeven>, Three>();
    assert_defeq::<Instr::OpCount::Call<Reorder>, Four>();
    assert_defeq::<Instr::OpCount::Call<AddInputs>, One>();
    assert_defeq::<Instr::OpCount::Call<RoundTrip>, Two>();
    assert_defeq::<Instr::OpCount::Call<DupThenPop>, Two>();
    assert_defeq::<Instr::OpCount::Call<SwapNop>, One>();
    assert_defeq::<Instr::OpCount::Call<Instr::Nop<Two>>, Zero>();
    assert_defeq::<Instr::OpCount::Call<Instr::Seq<Instr::Nop<Two>, Instr::Nop<Two>>>, Zero>();

    assert_defeq::<Instr::IsBalanced::Call<RoundTrip>, TBool::True>();
    assert_defeq::<Instr::IsBalanced::Call<DupThenPop>, TBool::True>();
    assert_defeq::<Instr::IsBalanced::Call<SwapNop>, TBool::True>();
    assert_defeq::<Instr::IsBalanced::Call<Instr::Nop<Two>>, TBool::True>();
    assert_defeq::<Instr::IsBalanced::Call<Product>, TBool::False>();
    assert_defeq::<Instr::IsBalanced::Call<AddInputs>, TBool::False>();
    assert_defeq::<Instr::IsBalanced::Call<Unbalanced>, TBool::False>();
    assert_defeq::<Instr::IsBalanced::Call<Instr::Push<Two>>, TBool::False>();
}

#[test]
fn atb_index_projections() {
    assert_defeq::<<Product as Instr::HasElim>::Before, Zero>();
    assert_defeq::<<Product as Instr::HasElim>::After, One>();
    assert_defeq::<<Reorder as Instr::HasElim>::Before, Zero>();
    assert_defeq::<<Reorder as Instr::HasElim>::After, One>();
    assert_defeq::<<AddInputs as Instr::HasElim>::Before, Two>();
    assert_defeq::<<AddInputs as Instr::HasElim>::After, One>();

    assert_defeq::<<Instr::Push<Two> as Instr::HasElim>::Before, Two>();
    assert_defeq::<<Instr::Push<Two> as Instr::HasElim>::After, Three>();
    assert_defeq::<<Instr::Pop<Two> as Instr::HasElim>::Before, Three>();
    assert_defeq::<<Instr::Pop<Two> as Instr::HasElim>::After, Two>();
    assert_defeq::<<Instr::Swap<Zero> as Instr::HasElim>::Before, Two>();
    assert_defeq::<<Instr::Swap<Zero> as Instr::HasElim>::After, Two>();
    assert_defeq::<<Instr::Nop<Two> as Instr::HasElim>::Before, Two>();
    assert_defeq::<<Instr::Nop<Two> as Instr::HasElim>::After, Two>();
}

#[test]
fn closed_product_evaluates() {
    let chunk = Chunk::push::<Zero>(3)
        .then(Chunk::push::<One>(4))
        .then(Chunk::add::<Zero>())
        .then(Chunk::push::<One>(5))
        .then(Chunk::mul::<Zero>())
        .named("product");
    assert_eq!(chunk.eval_closed(), 35);
    assert_eq!(
        chunk.ops(),
        &[Op::Push(3), Op::Push(4), Op::Add, Op::Push(5), Op::Mul]
    );
    assert_eq!(
        chunk.disassembly(),
        "product: push 3; push 4; add; push 5; mul"
    );
}

#[test]
fn dup_squares_and_swap_reorders() {
    let square = Chunk::push::<Zero>(7)
        .then(Chunk::dup::<Zero>())
        .then(Chunk::mul::<Zero>())
        .named("square");
    assert_eq!(square.eval_closed(), 49);
    assert_eq!(square.ops(), &[Op::Push(7), Op::Dup, Op::Mul]);

    let reorder = Chunk::push::<Zero>(1)
        .then(Chunk::push::<One>(2))
        .then(Chunk::swap::<Zero>())
        .then(Chunk::pop::<One>())
        .named("reorder");
    assert_eq!(
        reorder.ops(),
        &[Op::Push(1), Op::Push(2), Op::Swap, Op::Pop]
    );
    assert_eq!(reorder.eval_from(&[]).unwrap(), vec![2]);
}

#[test]
fn nop_preserves_inputs_for_eval_from() {
    let add = Chunk::nop::<Two>()
        .then(Chunk::add::<Zero>())
        .named("add-inputs");
    assert_eq!(add.eval_from(&[10, 20]).unwrap(), vec![30]);

    let too_few = add.eval_from(&[10]).unwrap_err();
    assert!(too_few.contains("expected 2 initial stack values"));
}

#[test]
fn heterogeneous_dyn_inspection() {
    let chunk = Chunk::push::<Zero>(3)
        .then(Chunk::push::<One>(4))
        .then(Chunk::add::<Zero>())
        .named("sum");
    let audited = Executable::Data::<AddThreeFour, AuditBuf>::new(AuditBuf::new(
        "audited-sum",
        vec![Op::Push(30), Op::Push(4), Op::Add],
    ));
    let views: [&dyn Executable::AsDynTrait<AddThreeFour>; 2] = [chunk.as_dyn(), &audited];
    assert_eq!(
        inspect_executables(&views),
        vec![
            String::from("sum: push 3; push 4; add"),
            String::from("audited-sum: push 30; push 4; add"),
        ]
    );
}
