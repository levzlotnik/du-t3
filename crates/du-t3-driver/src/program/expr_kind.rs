//! Typed mirror of `du_t3_core::Dtt::ExprKind` and `tcx` query engine for
//! classifying any `Ty<'tcx>` before evaluation (`<ty as Dtt::Expr>::__DttExprKind`).

#![allow(dead_code)]

use rustc_middle::ty::{self, Ty, TyCtxt, TyKind};

use crate::compat;

use super::{KernelDefs, Program};

/// Typed mirror of the 17 relational constructors of `du_t3_core::Dtt::ExprKind`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExprKind<'tcx> {
    /// `zenum` type former (`Dom::AsType<...>`).
    Zenum,
    /// `zenum` constructor belonging to `of` (`Dom::AsType<...>`).
    ZenumCtor {
        /// Owning `zenum` type former.
        of: Ty<'tcx>,
    },
    /// `zstruct` type former (`Dom::AsType<...>`).
    Zstruct,
    /// `zstruct` data carrier belonging to `of` (`Dom::AsType<...>`).
    ZstructData {
        /// Owning `zstruct` type former.
        of: Ty<'tcx>,
    },
    /// `decl zfn` Pi type former (`Sig::AsType<...>`).
    Pi,
    /// `decl zfn` lambda value belonging to `of` (`Sig::AsType<...>`).
    PiLambda {
        /// Owning Pi signature type former.
        of: Ty<'tcx>,
    },
    /// Function term token (`Fn::AsTerm`, named attachment handle).
    Zfn,
    /// Unevaluated `zfn` application belonging to `fn_term` (`Fn::AsTerm`).
    ZfnApp {
        /// Function term token.
        fn_term: Ty<'tcx>,
    },
    /// Higher-order Pi application belonging to `sig` (`Sig::AsType<...>`).
    PiApp {
        /// Owning Pi signature type former.
        sig: Ty<'tcx>,
    },
    /// Ad-hoc attachment adapter linking `sig` (`Sig::AsType<...>`) and `fn_term`.
    PiAdapter {
        /// Target Pi signature type former.
        sig: Ty<'tcx>,
        /// Target function term token or named attachment handle.
        fn_term: Ty<'tcx>,
    },
    /// Eliminator motive over domain `dom`.
    Motive {
        /// Eliminated domain type former.
        dom: Ty<'tcx>,
    },
    /// Eliminator matcher over domain `dom` and motive `motive`.
    Matcher {
        /// Eliminated domain type former.
        dom: Ty<'tcx>,
        /// Associated motive expression.
        motive: Ty<'tcx>,
    },
    /// Match arm carrier belonging to `matcher` over `dom` and `motive`.
    MatchArm {
        /// Eliminated domain type former.
        dom: Ty<'tcx>,
        /// Associated motive expression.
        motive: Ty<'tcx>,
        /// Associated matcher expression.
        matcher: Ty<'tcx>,
    },
    /// Inline struct-literal carrier (`_struct_k::Carrier`) belonging to `of`.
    StructCarrier {
        /// Owning `zstruct` type former.
        of: Ty<'tcx>,
    },
    /// Compute-block capture carrier (`_block_k::LocalCapture`).
    Block,
    /// Internal synthetic motive type former (`MatchAsType`, `ApplyAsType`).
    InternalType,
    /// Reserved for typed holes (`?`).
    Hole,
}

/// Decode a normalized `Dtt::ExprKind` ADT type into [`ExprKind`].
pub fn decode_expr_kind<'tcx>(kernel: &KernelDefs, kind_ty: Ty<'tcx>) -> Option<ExprKind<'tcx>> {
    let TyKind::Adt(adt, args) = kind_ty.kind() else {
        return None;
    };
    let did = adt.did();
    let mut tys = args.types();
    if did == kernel.expr_kind_zenum {
        Some(ExprKind::Zenum)
    } else if did == kernel.expr_kind_zenum_ctor {
        Some(ExprKind::ZenumCtor { of: tys.next()? })
    } else if did == kernel.expr_kind_zstruct {
        Some(ExprKind::Zstruct)
    } else if did == kernel.expr_kind_zstruct_data {
        Some(ExprKind::ZstructData { of: tys.next()? })
    } else if did == kernel.expr_kind_pi {
        Some(ExprKind::Pi)
    } else if did == kernel.expr_kind_pi_lambda {
        Some(ExprKind::PiLambda { of: tys.next()? })
    } else if did == kernel.expr_kind_zfn {
        Some(ExprKind::Zfn)
    } else if did == kernel.expr_kind_zfn_app {
        Some(ExprKind::ZfnApp {
            fn_term: tys.next()?,
        })
    } else if did == kernel.expr_kind_pi_app {
        Some(ExprKind::PiApp { sig: tys.next()? })
    } else if did == kernel.expr_kind_pi_adapter {
        Some(ExprKind::PiAdapter {
            sig: tys.next()?,
            fn_term: tys.next()?,
        })
    } else if did == kernel.expr_kind_motive {
        Some(ExprKind::Motive { dom: tys.next()? })
    } else if did == kernel.expr_kind_matcher {
        Some(ExprKind::Matcher {
            dom: tys.next()?,
            motive: tys.next()?,
        })
    } else if did == kernel.expr_kind_match_arm {
        Some(ExprKind::MatchArm {
            dom: tys.next()?,
            motive: tys.next()?,
            matcher: tys.next()?,
        })
    } else if did == kernel.expr_kind_struct_carrier {
        Some(ExprKind::StructCarrier { of: tys.next()? })
    } else if did == kernel.expr_kind_block {
        Some(ExprKind::Block)
    } else if did == kernel.expr_kind_internal_type {
        Some(ExprKind::InternalType)
    } else if did == kernel.expr_kind_hole {
        Some(ExprKind::Hole)
    } else {
        None
    }
}

/// Classify `ty` by normalizing `<ty as du_t3_core::Expr>::__DttExprKind` in
/// `param_env` and decoding the resulting relational `Dtt::ExprKind` tag.
pub fn classify_expr_kind<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    param_env: ty::ParamEnv<'tcx>,
    ty: Ty<'tcx>,
) -> Option<ExprKind<'tcx>> {
    let proj = compat::new_projection(tcx, prog.kernel.expr_kind_assoc, ty);
    let norm = compat::normalize_ty(tcx, param_env, proj);
    decode_expr_kind(&prog.kernel, norm)
}
