//! CLI query handlers for `list-holes`, `inspect-hole`, and `fill-holes`.

use std::ffi::OsString;
use std::process::ExitCode;

use du_t3_driver::service::{
    FillHolesResult, HoleInfoView, InspectHoleResult, WorkspaceService,
};

use super::args::{QueryArgs, parse_query_args, print_json, reject_positionals};

/// Parse fill pairs from `--fill` specs and positional arguments.
pub(super) fn collect_fills(args: QueryArgs, subcmd: &str) -> Result<Vec<(String, String)>, ExitCode> {
    let mut fills = args.fills;
    let pos = &args.positionals;
    if pos.is_empty() {
        return Ok(fills);
    }
    if pos.iter().all(|item| item.contains('=')) {
        for spec in pos {
            let Some((hole, expr)) = spec.split_once('=') else {
                return Err(ExitCode::from(2));
            };
            let hole = hole.trim().trim_start_matches('?');
            if hole.is_empty() {
                eprintln!("[dtt] `{subcmd}` positional fill `{spec}` needs a hole name before `=`");
                return Err(ExitCode::from(2));
            }
            fills.push((hole.to_string(), expr.to_string()));
        }
        return Ok(fills);
    }
    if pos.len() == 2 {
        let hole = pos[0].trim().trim_start_matches('?');
        if hole.is_empty() {
            eprintln!("[dtt] `{subcmd}` needs a hole name");
            return Err(ExitCode::from(2));
        }
        fills.push((hole.to_string(), pos[1].clone()));
        return Ok(fills);
    }
    if pos.len() % 2 == 0 {
        for pair in pos.chunks(2) {
            let hole = pair[0].trim().trim_start_matches('?');
            if hole.is_empty() {
                eprintln!("[dtt] `{subcmd}` needs a hole name");
                return Err(ExitCode::from(2));
            }
            fills.push((hole.to_string(), pair[1].clone()));
        }
        return Ok(fills);
    }
    eprintln!(
        "[dtt] usage: cargo du-t3 {subcmd} [--fill <hole>=<expr>]... [<hole> <expr> ...] [--apply] [--json]"
    );
    Err(ExitCode::from(2))
}

/// Print one compact hole list entry in human-readable form.
fn print_hole_item(item: &du_t3_driver::service::HoleListItem) {
    if item.file.is_empty() {
        println!("?{} at <unknown>", item.key);
    } else {
        println!(
            "?{} ({}) at {}:{} [{}] ({} in-scope)",
            item.key
                .rsplit("::")
                .next()
                .unwrap_or(&item.key),
            item.key,
            item.file,
            item.line,
            item.expected,
            item.in_scope_count
        );
    }
}

/// Render one inspected hole for terminal output.
fn print_inspect_hole(info: &InspectHoleResult) {
    let loc = match (&info.file, info.line) {
        (Some(file), Some(line)) => format!("{file}:{line}"),
        _ => "<unknown>".to_string(),
    };
    println!("?{} ({}) at {loc}", info.name, info.key);
    if let Some(site) = &info.site {
        println!("  site ({}): {}", site.kind, site.enclosing_expr);
    }
    if !info.goal.direct.is_empty() {
        println!("  direct:   {}", info.goal.direct.join(" + "));
    }
    if !info.goal.indirect.is_empty() {
        println!("  indirect:");
        for ind in &info.goal.indirect {
            println!("    - {ind}");
        }
    }
    if !info.context.is_empty() {
        println!("  context:");
        for entry in &info.context {
            if entry.bounds.is_empty() {
                println!("    - {}", entry.name);
            } else {
                println!("    - {}: {}", entry.name, entry.bounds.join(" + "));
            }
        }
    }
    if !info.suggestions.in_scope.is_empty() {
        println!("  in scope: {}", info.suggestions.in_scope.join(", "));
    }
    if !info.suggestions.constructors.is_empty() {
        println!("  ctors:    {}", info.suggestions.constructors.join(", "));
    }
    if !info.suggestions.functions.is_empty() {
        println!("  zfns:     {}", info.suggestions.functions.join(", "));
    }
    if !info.matchable_bindings.is_empty() {
        println!("  matchable bindings:");
        for binding in &info.matchable_bindings {
            println!(
                "    - {}: {} {}",
                binding.name,
                binding.domain,
                binding.snippet
            );
        }
    }
}

/// Render remaining hole info compactly.
fn print_remaining_hole(key: &str, info: &HoleInfoView) {
    println!("  - ?{} ({key}): {}", info.name, info.goal.direct.join(" + "));
}

/// `cargo du-t3 list-holes [--file <f>] [--owner <fn>] [--limit N] [--offset N] [--json]`
pub(crate) fn run_list_holes(rest: &[OsString]) -> ExitCode {
    let args = match parse_query_args(rest, "list-holes") {
        Ok(args) => args,
        Err(err) => {
            eprintln!("[dtt] {err}");
            return ExitCode::from(2);
        }
    };
    if let Err(code) = reject_positionals(&args, "list-holes") {
        return code;
    }
    let service = WorkspaceService::new(args.project_dir);
    let limit = args.limit.unwrap_or(50);
    let result = match service.list_holes(
        args.file.as_deref(),
        args.owner.as_deref(),
        limit,
        args.offset,
        args.package.as_deref(),
    ) {
        Ok(result) => result,
        Err(err) => {
            eprintln!("[dtt] {err}");
            return ExitCode::from(1);
        }
    };
    if args.json {
        return print_json(&result);
    }
    if result.holes.is_empty() {
        println!("No named typed holes found.");
        return ExitCode::SUCCESS;
    }
    for item in &result.holes {
        print_hole_item(item);
    }
    if result.total > result.holes.len() {
        println!(
            "showing {} of {} hole(s); use --limit/--offset to page",
            result.holes.len(),
            result.total
        );
    }
    ExitCode::SUCCESS
}

/// `cargo du-t3 inspect-hole <hole> [--max-functions N] [--json]`
pub(crate) fn run_inspect_hole(rest: &[OsString]) -> ExitCode {
    let args = match parse_query_args(rest, "inspect-hole") {
        Ok(args) => args,
        Err(err) => {
            eprintln!("[dtt] {err}");
            return ExitCode::from(2);
        }
    };
    if args.positionals.len() != 1 {
        eprintln!("[dtt] usage: cargo du-t3 inspect-hole <hole> [--max-functions N] [--json]");
        return ExitCode::from(2);
    }
    let service = WorkspaceService::new(args.project_dir);
    let max_functions = args.max_functions.unwrap_or(10);
    let result = match service.inspect_hole(
        &args.positionals[0],
        max_functions,
        args.package.as_deref(),
    ) {
        Ok(result) => result,
        Err(err) => {
            eprintln!("[dtt] {err}");
            return ExitCode::from(1);
        }
    };
    if args.json {
        return print_json(&result);
    }
    print_inspect_hole(&result);
    ExitCode::SUCCESS
}

/// Render `fill-holes` result in human-readable form.
fn print_fill_result(result: &FillHolesResult) -> ExitCode {
    if result.typechecks {
        let status = if result.applied { "applied" } else { "dry-run ok" };
        println!(
            "{status}: {} fill(s) typecheck (crate_ok={})",
            result.fills.len(),
            result.crate_ok
        );
        for fill in &result.fills {
            println!("  - {} -> `{}`", fill.hole, fill.replacement);
        }
        if !result.new_holes.is_empty() {
            println!("new holes:");
            for key in &result.new_holes {
                println!("  - {key}");
            }
        }
        if !result.remaining_holes_in_touched_files.is_empty() {
            println!(
                "remaining holes in touched files ({}):",
                result.remaining_holes_in_touched_files.len()
            );
            for (key, info) in &result.remaining_holes_in_touched_files {
                print_remaining_hole(key, info);
            }
        }
        ExitCode::SUCCESS
    } else {
        eprintln!(
            "[dtt] fill-holes failed typechecking ({} error(s)):",
            result.errors.len()
        );
        for err in &result.errors {
            eprintln!("  - {}", err.message);
        }
        ExitCode::from(1)
    }
}

/// `cargo du-t3 fill-holes [--fill <hole>=<expr>]... [<hole> <expr> ...] [--apply] [--json]`
pub(crate) fn run_fill_holes(rest: &[OsString]) -> ExitCode {
    let args = match parse_query_args(rest, "fill-holes") {
        Ok(args) => args,
        Err(err) => {
            eprintln!("[dtt] {err}");
            return ExitCode::from(2);
        }
    };
    let package = args.package.clone();
    let json = args.json;
    let apply = args.apply;
    let project_dir = args.project_dir.clone();
    let fills = match collect_fills(args, "fill-holes") {
        Ok(fills) => fills,
        Err(code) => return code,
    };
    if fills.is_empty() {
        eprintln!(
            "[dtt] usage: cargo du-t3 fill-holes [--fill <hole>=<expr>]... [<hole> <expr> ...] [--apply] [--json]"
        );
        return ExitCode::from(2);
    }
    let service = WorkspaceService::new(project_dir);
    let result = match service.fill_holes(&fills, apply, package.as_deref()) {
        Ok(result) => result,
        Err(err) => {
            eprintln!("[dtt] {err}");
            return ExitCode::from(1);
        }
    };
    if json {
        let ok = result.typechecks;
        let code = print_json(&result);
        if code != ExitCode::SUCCESS {
            return code;
        }
        return if ok { ExitCode::SUCCESS } else { ExitCode::from(1) };
    }
    print_fill_result(&result)
}
