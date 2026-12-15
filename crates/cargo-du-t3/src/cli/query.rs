//! Direct CLI query subcommands backed by [`du_t3_driver::service::WorkspaceService`]:
//! `check --json`, `holes`, `fill-hole`, `show-definition`, `list`, `eval`,
//! `check-eq`, `suggest-arms`, and `inspect-goal`.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::PathBuf;
use std::process::ExitCode;

use serde::Serialize;

use du_t3_driver::diag::HoleInfoView;
use du_t3_driver::service::WorkspaceService;

/// Shared query options parsed across CLI query subcommands.
struct QueryArgs {
    project_dir: PathBuf,
    package: Option<String>,
    json: bool,
    apply: bool,
    imports: Vec<String>,
    hole_filter: Option<String>,
    positionals: Vec<String>,
}

/// Parse common query flags plus positional arguments.
fn parse_query_args(
    rest: &[OsString],
    subcmd: &str,
    allow_imports: bool,
    allow_hole_filter: bool,
    allow_apply: bool,
) -> Result<QueryArgs, String> {
    let mut project_dir = PathBuf::from(".");
    let mut package: Option<String> = None;
    let mut json = false;
    let mut apply = false;
    let mut imports: Vec<String> = Vec::new();
    let mut hole_filter: Option<String> = None;
    let mut positionals: Vec<String> = Vec::new();

    let mut i = 0;
    while i < rest.len() {
        let arg = rest[i].to_string_lossy();
        if arg == "--json" {
            json = true;
        } else if allow_apply && arg == "--apply" {
            apply = true;
        } else if let Some(val) = arg.strip_prefix("--project-dir=") {
            if val.is_empty() {
                return Err("`--project-dir` needs a directory".to_string());
            }
            project_dir = PathBuf::from(val);
        } else if arg == "--project-dir" {
            i += 1;
            let Some(val) = rest.get(i) else {
                return Err("`--project-dir` needs a directory".to_string());
            };
            project_dir = PathBuf::from(val);
        } else if let Some(val) = arg.strip_prefix("--package=") {
            package = Some(val.to_string());
        } else if arg == "--package" || arg == "-p" {
            i += 1;
            let Some(val) = rest.get(i) else {
                return Err("`--package` needs a package name".to_string());
            };
            package = Some(val.to_string_lossy().into_owned());
        } else if allow_imports && arg.starts_with("--import=") {
            let val = arg.strip_prefix("--import=").unwrap_or("");
            imports.push(val.to_string());
        } else if allow_imports && arg == "--import" {
            i += 1;
            let Some(val) = rest.get(i) else {
                return Err("`--import` needs a Rust `use` path".to_string());
            };
            imports.push(val.to_string_lossy().into_owned());
        } else if allow_hole_filter && arg.starts_with("--hole=") {
            let val = arg.strip_prefix("--hole=").unwrap_or("");
            hole_filter = Some(val.trim_start_matches('?').to_string());
        } else if allow_hole_filter && arg == "--hole" {
            i += 1;
            let Some(val) = rest.get(i) else {
                return Err("`--hole` needs a hole name".to_string());
            };
            hole_filter = Some(val.to_string_lossy().trim_start_matches('?').to_string());
        } else if arg.starts_with('-') {
            return Err(format!("unknown `{subcmd}` flag `{arg}`"));
        } else {
            positionals.push(arg.into_owned());
        }
        i += 1;
    }

    Ok(QueryArgs {
        project_dir,
        package,
        json,
        apply,
        imports,
        hole_filter,
        positionals,
    })
}

/// Serialize `value` as pretty JSON to stdout.
fn print_json<T: Serialize>(value: &T) -> ExitCode {
    match serde_json::to_string_pretty(value) {
        Ok(text) => {
            println!("{text}");
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("[dtt] cannot serialize JSON output: {err}");
            ExitCode::from(1)
        }
    }
}

/// `cargo du-t3 check --json [-p <pkg>] [--project-dir <dir>]`
pub(crate) fn run_check_json(rest: &[OsString]) -> ExitCode {
    let args = match parse_query_args(rest, "check --json", false, false, false) {
        Ok(a) => a,
        Err(err) => {
            eprintln!("[dtt] {err}");
            return ExitCode::from(2);
        }
    };
    if !args.positionals.is_empty() {
        eprintln!(
            "[dtt] unexpected arguments for `check --json`: {}",
            args.positionals.join(" ")
        );
        return ExitCode::from(2);
    }
    let service = WorkspaceService::new(args.project_dir);
    let result = match service.check_crate(args.package.as_deref()) {
        Ok(res) => res,
        Err(err) => {
            eprintln!("[dtt] {err}");
            return ExitCode::from(1);
        }
    };
    let ok = result.ok;
    let code = print_json(&result);
    if code != ExitCode::SUCCESS {
        return code;
    }
    if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

/// Render one [`HoleInfoView`] cleanly for terminal output.
fn print_hole_human(key: &str, info: &HoleInfoView) {
    let loc = info
        .span
        .as_ref()
        .map(|s| format!("{}:{}:{}", s.file, s.line, s.col))
        .unwrap_or_else(|| "<unknown>".to_string());
    println!("?{} ({key}) at {loc}", info.name);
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
}

/// `cargo du-t3 holes [--json] [--hole <name>] [-p <pkg>] [--project-dir <dir>]`
pub(crate) fn run_holes(rest: &[OsString]) -> ExitCode {
    let args = match parse_query_args(rest, "holes", false, true, false) {
        Ok(a) => a,
        Err(err) => {
            eprintln!("[dtt] {err}");
            return ExitCode::from(2);
        }
    };
    if !args.positionals.is_empty() {
        eprintln!(
            "[dtt] unexpected arguments for `holes`: {}",
            args.positionals.join(" ")
        );
        return ExitCode::from(2);
    }
    let service = WorkspaceService::new(args.project_dir);
    let mut holes = match service.holes(args.package.as_deref()) {
        Ok(map) => map,
        Err(err) => {
            eprintln!("[dtt] {err}");
            return ExitCode::from(1);
        }
    };
    if let Some(filter) = &args.hole_filter {
        let filtered: BTreeMap<String, HoleInfoView> = holes
            .into_iter()
            .filter(|(key, info)| key == filter || info.name == *filter)
            .collect();
        holes = filtered;
    }
    if args.json {
        return print_json(&holes);
    }
    if holes.is_empty() {
        println!("No named typed holes found.");
        return ExitCode::SUCCESS;
    }
    for (idx, (key, info)) in holes.iter().enumerate() {
        if idx > 0 {
            println!();
        }
        print_hole_human(key, info);
    }
    ExitCode::SUCCESS
}

/// `cargo du-t3 list [--json] [-p <pkg>] [--project-dir <dir>]`
pub(crate) fn run_list(rest: &[OsString]) -> ExitCode {
    let args = match parse_query_args(rest, "list", false, false, false) {
        Ok(a) => a,
        Err(err) => {
            eprintln!("[dtt] {err}");
            return ExitCode::from(2);
        }
    };
    if !args.positionals.is_empty() {
        eprintln!(
            "[dtt] unexpected arguments for `list`: {}",
            args.positionals.join(" ")
        );
        return ExitCode::from(2);
    }
    let service = WorkspaceService::new(args.project_dir);
    let summary = match service.list_program(args.package.as_deref()) {
        Ok(s) => s,
        Err(err) => {
            eprintln!("[dtt] {err}");
            return ExitCode::from(1);
        }
    };
    if args.json {
        return print_json(&summary);
    }
    println!("crate: {}", summary.crate_name);
    if !summary.zenums.is_empty() {
        println!("zenums ({}):", summary.zenums.len());
        for z in &summary.zenums {
            let ctors: Vec<&str> = z.ctors.iter().map(|c| c.name.as_str()).collect();
            println!("  {} [{}]", z.name, ctors.join(", "));
        }
    }
    if !summary.zstructs.is_empty() {
        println!("zstructs ({}):", summary.zstructs.len());
        for s in &summary.zstructs {
            let items: Vec<&str> = s.items.iter().map(|i| i.name.as_str()).collect();
            println!("  {} {{ {} }}", s.name, items.join(", "));
        }
    }
    if !summary.decl_zfns.is_empty() {
        println!("decl zfns ({}):", summary.decl_zfns.len());
        for d in &summary.decl_zfns {
            let ret = d.return_bound.as_deref().unwrap_or("_");
            println!("  {} -> {ret}", d.name);
        }
    }
    if !summary.zfns.is_empty() {
        println!("zfns ({}):", summary.zfns.len());
        for f in &summary.zfns {
            let ret = f.return_bound.as_deref().unwrap_or("_");
            let hole_note = if f.holes.is_empty() {
                String::new()
            } else {
                format!(" ({} hole(s))", f.holes.len())
            };
            println!("  {} -> {ret}{hole_note}", f.name);
        }
    }
    if !summary.holes.is_empty() {
        println!("holes ({}):", summary.holes.len());
        for key in summary.holes.keys() {
            println!("  {key}");
        }
    }
    ExitCode::SUCCESS
}

/// `cargo du-t3 eval <expr> [--import <path>]... [--json] [-p <pkg>] [--project-dir <dir>]`
pub(crate) fn run_eval(rest: &[OsString]) -> ExitCode {
    let args = match parse_query_args(rest, "eval", true, false, false) {
        Ok(a) => a,
        Err(err) => {
            eprintln!("[dtt] {err}");
            return ExitCode::from(2);
        }
    };
    if args.positionals.len() != 1 {
        eprintln!("[dtt] usage: cargo du-t3 eval <expr> [--import <path>]... [--json]");
        return ExitCode::from(2);
    }
    let expr = &args.positionals[0];
    let service = WorkspaceService::new(args.project_dir);
    let result = match service.eval(expr, &args.imports, args.package.as_deref()) {
        Ok(res) => res,
        Err(err) => {
            eprintln!("[dtt] {err}");
            return ExitCode::from(1);
        }
    };
    if args.json {
        let ok = result.ok;
        let code = print_json(&result);
        if code != ExitCode::SUCCESS {
            return code;
        }
        return if ok { ExitCode::SUCCESS } else { ExitCode::from(1) };
    }
    if result.ok {
        let norm = result.normalized.as_deref().unwrap_or("<unknown>");
        match &result.inferred_type {
            Some(ty) => println!("{norm} : {ty}"),
            None => println!("{norm}"),
        }
        ExitCode::SUCCESS
    } else {
        eprintln!(
            "[dtt] eval failed: {}",
            result.error.as_deref().unwrap_or("unknown error")
        );
        ExitCode::from(1)
    }
}

/// `cargo du-t3 check-eq <lhs> <rhs> [--import <path>]... [--json] [-p <pkg>] [--project-dir <dir>]`
pub(crate) fn run_check_eq(rest: &[OsString]) -> ExitCode {
    let args = match parse_query_args(rest, "check-eq", true, false, false) {
        Ok(a) => a,
        Err(err) => {
            eprintln!("[dtt] {err}");
            return ExitCode::from(2);
        }
    };
    if args.positionals.len() != 2 {
        eprintln!("[dtt] usage: cargo du-t3 check-eq <lhs> <rhs> [--import <path>]... [--json]");
        return ExitCode::from(2);
    }
    let service = WorkspaceService::new(args.project_dir);
    let result = match service.check_eq(
        &args.positionals[0],
        &args.positionals[1],
        &args.imports,
        args.package.as_deref(),
    ) {
        Ok(res) => res,
        Err(err) => {
            eprintln!("[dtt] {err}");
            return ExitCode::from(1);
        }
    };
    if args.json {
        let ok_eq = result.ok && result.equal;
        let code = print_json(&result);
        if code != ExitCode::SUCCESS {
            return code;
        }
        return if ok_eq {
            ExitCode::SUCCESS
        } else {
            ExitCode::from(1)
        };
    }
    if !result.ok {
        eprintln!(
            "[dtt] check-eq failed: {}",
            result.error.as_deref().unwrap_or("unknown error")
        );
        return ExitCode::from(1);
    }
    if result.equal {
        let norm = result.lhs_normalized.as_deref().unwrap_or(&result.lhs);
        println!("equal ({norm})");
        ExitCode::SUCCESS
    } else {
        println!(
            "not equal:\n  lhs: {}\n  rhs: {}",
            result.lhs_normalized.as_deref().unwrap_or(&result.lhs),
            result.rhs_normalized.as_deref().unwrap_or(&result.rhs),
        );
        ExitCode::from(1)
    }
}

/// `cargo du-t3 suggest-arms <domain> [--json] [-p <pkg>] [--project-dir <dir>]`
pub(crate) fn run_suggest_arms(rest: &[OsString]) -> ExitCode {
    let args = match parse_query_args(rest, "suggest-arms", false, false, false) {
        Ok(a) => a,
        Err(err) => {
            eprintln!("[dtt] {err}");
            return ExitCode::from(2);
        }
    };
    if args.positionals.len() != 1 {
        eprintln!("[dtt] usage: cargo du-t3 suggest-arms <domain> [--json]");
        return ExitCode::from(2);
    }
    let service = WorkspaceService::new(args.project_dir);
    let result = match service.suggest_arms(&args.positionals[0], args.package.as_deref()) {
        Ok(res) => res,
        Err(err) => {
            eprintln!("[dtt] {err}");
            return ExitCode::from(1);
        }
    };
    if args.json {
        return print_json(&result);
    }
    println!("{}", result.snippet);
    ExitCode::SUCCESS
}

/// Parse `<file>:<line>:<col>` from the right so paths containing colons still
/// parse cleanly.
fn parse_location(spec: &str) -> Option<(&str, usize, usize)> {
    let (head, col_str) = spec.rsplit_once(':')?;
    let (file, line_str) = head.rsplit_once(':')?;
    let line = line_str.parse::<usize>().ok()?;
    let col = col_str.parse::<usize>().ok()?;
    Some((file, line, col))
}

/// `cargo du-t3 inspect-goal <file:line:col> [--json] [-p <pkg>] [--project-dir <dir>]`
pub(crate) fn run_inspect_goal(rest: &[OsString]) -> ExitCode {
    let args = match parse_query_args(rest, "inspect-goal", false, false, false) {
        Ok(a) => a,
        Err(err) => {
            eprintln!("[dtt] {err}");
            return ExitCode::from(2);
        }
    };
    if args.positionals.len() != 1 {
        eprintln!("[dtt] usage: cargo du-t3 inspect-goal <file:line:col> [--json]");
        return ExitCode::from(2);
    }
    let Some((file, line, col)) = parse_location(&args.positionals[0]) else {
        eprintln!(
            "[dtt] invalid location `{}`; expected `<file>:<line>:<col>`",
            args.positionals[0]
        );
        return ExitCode::from(2);
    };
    let service = WorkspaceService::new(args.project_dir);
    let result = match service.inspect_goal(file, line, col, args.package.as_deref()) {
        Ok(res) => res,
        Err(err) => {
            eprintln!("[dtt] {err}");
            return ExitCode::from(1);
        }
    };
    if args.json {
        return print_json(&result);
    }
    match &result.enclosing_fn {
        Some(fn_name) => {
            println!("function: {fn_name}");
            if let Some(ret) = &result.return_bound {
                println!("return:   {ret}");
            }
            if !result.ambient_bindings.is_empty() {
                println!("ambient:");
                for b in &result.ambient_bindings {
                    println!("  - {}: {}", b.name, b.bound);
                }
            }
            if let Some(dom) = &result.scrutinee_domain {
                println!("scrutinee domain: {dom}");
            }
            if !result.missing_arms.is_empty() {
                println!("missing arms: {}", result.missing_arms.join(", "));
            }
            if !result.holes.is_empty() {
                println!("holes:");
                for (name, info) in &result.holes {
                    println!("  - ?{name}: {}", info.goal.direct.join(" + "));
                }
            }
        }
        None => println!("No DTT function at {file}:{line}:{col}."),
    }
    ExitCode::SUCCESS
}

/// `cargo du-t3 show-definition <name> [--json] [-p <pkg>] [--project-dir <dir>]`
pub(crate) fn run_show_definition(rest: &[OsString]) -> ExitCode {
    let args = match parse_query_args(rest, "show-definition", false, false, false) {
        Ok(a) => a,
        Err(err) => {
            eprintln!("[dtt] {err}");
            return ExitCode::from(2);
        }
    };
    if args.positionals.len() != 1 {
        eprintln!("[dtt] usage: cargo du-t3 show-definition <name> [--json]");
        return ExitCode::from(2);
    }
    let service = WorkspaceService::new(args.project_dir);
    let result = match service.show_definition(&args.positionals[0], args.package.as_deref()) {
        Ok(res) => res,
        Err(err) => {
            eprintln!("[dtt] {err}");
            return ExitCode::from(1);
        }
    };
    if args.json {
        return print_json(&result);
    }
    println!(
        "{} `{}` ({}:{}-{}):",
        result.kind, result.name, result.span.file, result.span.line, result.span.end_line
    );
    println!("{}", result.source);
    ExitCode::SUCCESS
}

/// `cargo du-t3 fill-hole <hole> <expr> [--apply] [--json] [-p <pkg>] [--project-dir <dir>]`
pub(crate) fn run_fill_hole(rest: &[OsString]) -> ExitCode {
    let args = match parse_query_args(rest, "fill-hole", false, false, true) {
        Ok(a) => a,
        Err(err) => {
            eprintln!("[dtt] {err}");
            return ExitCode::from(2);
        }
    };
    if args.positionals.len() != 2 {
        eprintln!("[dtt] usage: cargo du-t3 fill-hole <hole> <expr> [--apply] [--json]");
        return ExitCode::from(2);
    }
    let service = WorkspaceService::new(args.project_dir);
    let result = match service.fill_hole(
        &args.positionals[0],
        &args.positionals[1],
        args.apply,
        args.package.as_deref(),
    ) {
        Ok(res) => res,
        Err(err) => {
            eprintln!("[dtt] {err}");
            return ExitCode::from(1);
        }
    };
    if args.json {
        let ok = result.typechecks;
        let code = print_json(&result);
        if code != ExitCode::SUCCESS {
            return code;
        }
        return if ok { ExitCode::SUCCESS } else { ExitCode::from(1) };
    }
    if result.typechecks {
        let status = if result.applied { "applied" } else { "dry-run ok" };
        println!(
            "{status}: filled `{}` with `{}` ({} remaining hole(s))",
            result.hole,
            result.replacement,
            result.remaining_holes.len()
        );
        for (key, info) in &result.remaining_holes {
            println!("  - ?{} ({key}): {}", info.name, info.goal.direct.join(" + "));
        }
        ExitCode::SUCCESS
    } else {
        eprintln!(
            "[dtt] fill `{}` -> `{}` failed typechecking ({} error(s)):",
            result.hole,
            result.replacement,
            result.errors.len()
        );
        for err in &result.errors {
            eprintln!("  - {}", err.message);
        }
        ExitCode::from(1)
    }
}
