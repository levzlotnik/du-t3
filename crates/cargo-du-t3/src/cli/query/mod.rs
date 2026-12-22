//! Direct CLI query subcommands backed by [`du_t3_driver::service::WorkspaceService`]:
//! `check --json`, `list-holes`, `inspect-hole`, `fill-holes`, `list-program`,
//! `list-domain`, `find-by-type`, `show-definition`, `suggest-arms`,
//! `inspect-goal`, `eval`, `check-eq`, and `cargo-verify`.

mod args;
mod expr;
mod holes;
mod program;
mod verify;

pub(crate) use expr::{run_check_eq, run_check_json, run_eval};
pub(crate) use holes::{run_fill_holes, run_inspect_hole, run_list_holes};
pub(crate) use program::{
    run_find_by_type, run_inspect_goal, run_list_domain, run_list_program, run_show_definition,
    run_suggest_arms,
};
pub(crate) use verify::run_cargo_verify;
