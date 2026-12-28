//! Micro-task: four small userspace Rust APIs over `TVec`, `TFin`, and
//! `TNat`, expressed entirely in `Value` color with `:=` and `Eval<L> = R`.

du_t3::setup!();
use du_t3::std::{TFin, TNat, TVec};

du_t3::program! {
    use TVec::Append is zfn;

    /// Reify the length of `V`.
    ///
    /// The length is read from the `N` index of `V`.
    pub fn vec_len<T: Type, V: TVec::Value<T>>() -> usize
    where
        Eval<V::N>: TNat::Reify,
    {
        TNat::to_usize::<V::N>()
    }

    /// Reify the common length of two vectors whose `N` indices are
    /// definitionally equal.
    ///
    /// Vectors of different lengths fail to compile:
    /// ```compile_fail
    /// use du_t3::std::{TNat, TVec};
    /// use du_t3_ds_t7_micro_where_clauses::same_length;
    /// type V2 = TVec::lit![TNat::AsType; TNat::lit!(1), TNat::lit!(2)];
    /// type V3 = TVec::lit![TNat::AsType; TNat::lit!(1), TNat::lit!(2), TNat::lit!(3)];
    /// let _ = same_length::<TNat::AsType, V2, V3>();
    /// ```
    pub fn same_length<T: Type, V: TVec::Value<T>, W: TVec::Value<T, N := V::N>>() -> usize
    where
        Eval<V::N>: TNat::Reify,
    {
        TNat::to_usize::<V::N>()
    }

    /// Reify a bounded index `I` at its declared bound `N`.
    ///
    /// An index built at a different bound fails to compile:
    /// ```compile_fail
    /// use du_t3::std::{TFin, TNat};
    /// use du_t3_ds_t7_micro_where_clauses::fin_position;
    /// let _ = fin_position::<TNat::lit!(4), TFin::lit!(2 below 3)>();
    /// ```
    pub fn fin_position<N: TNat::Value, I: TFin::Value<N := N>>() -> usize
    where
        Eval<I>: TFin::Reify,
    {
        TFin::to_usize::<I>()
    }

    /// Reify the length of `Append<V, W>` through the directional evaluation
    /// equality `Eval<TVec::Append<T, V, W>> = Out`.
    pub fn append_len<
        T: Type,
        V: TVec::Value<T>,
        W: TVec::Value<T>,
        Out: TVec::Value<T>,
    >() -> usize
    where
        Eval<TVec::Append<T, V, W>> = Out,
        Eval<Out::N>: TNat::Reify,
    {
        TNat::to_usize::<Out::N>()
    }
}