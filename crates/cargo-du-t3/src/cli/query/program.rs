//! CLI query handlers for `list-program`, `list-domain`, `find-by-type`,
//! `show-definition`, `suggest-arms`, and `inspect-goal`.

use std::ffi::OsString;
use std::process::ExitCode;

use du_t3_driver::service::{
    DomainDetail, FindByTypeResult, ListDomainResult, ListProgramResult, WorkspaceService,
};

use super::args::{parse_location, parse_query_args, print_json, reject_positionals};

/// Render a `list-program` result for terminal output.
fn print_program(result: &ListProgramResult) {
    println!("crate: {}", result.crate_name);
    println!(
        "counts: {} zenum, {} zstruct, {} decl zfn, {} zfn, {} hole(s)",
        result.counts.zenums,
        result.counts.zstructs,
        result.counts.decl_zfns,
        result.counts.zfns,
        result.counts.holes
    );
    if !result.modules.is_empty() {
        println!("modules ({}):", result.modules.len());
        for module in &result.modules {
            println!(
                "  {} [{} zenum, {} zstruct, {} decl zfn, {} zfn, {} hole(s)]",
                module.module,
                module.zenums,
                module.zstructs,
                module.decl_zfns,
                module.zfns,
                module.holes
            );
        }
    }
    if !result.items.is_empty() {
        println!("items ({}):", result.items.len());
        for item in &result.items {
            let ret = item
                .return_bound
                .as_deref()
                .map(|ret| format!(" -> {ret}"))
                .unwrap_or_default();
            let params = if item.params.is_empty() {
                String::new()
            } else {
                format!("<{}>", item.params.join(", "))
            };
            let holes = if item.holes == 0 {
                String::new()
            } else {
                format!(" ({} hole(s))", item.holes)
            };
            println!("  [{}] {}{params}{ret}{holes}", item.kind, item.name);
        }
    }
}

/// Render a domain detail for terminal output.
fn print_domain(domain: &ListDomainResult) {
    println!("{} ({})", domain.name, domain.kind);
    if !domain.params.is_empty() {
        println!("  params: {}", domain.params.join(", "));
    }
    if !domain.indices.is_empty() {
        println!("  indices: {}", domain.indices.join(", "));
    }
    if domain.has_dyn_trait {
        println!("  has AsDynTrait");
    }
    for ctor in &domain.constructors {
        let fields: Vec<String> = ctor
            .fields
            .iter()
            .map(|f| format!("{}: {}", f.name, f.bound))
            .collect();
        println!("  ctor {} {{ {} }}", ctor.name, fields.join(", "));
        println!("    arm: {}", ctor.skeleton);
    }
    for item in &domain.items {
        let bound = item
            .bound
            .as_deref()
            .map(|b| format!(": {b}"))
            .unwrap_or_default();
        let default = if item.has_default { " (default)" } else { "" };
        println!("  {} {}{bound}{default}", item.kind, item.name);
        if let Some(default_src) = &item.default {
            println!("    default: {default_src}");
        }
    }
    if let Some(sig) = &domain.pi_signature {
        println!("  pi signature:");
        if !sig.params.is_empty() {
            println!("    params: {}", sig.params.join(", "));
        }
        for input in &sig.inputs {
            let bound = input.bound.as_deref().unwrap_or("...");
            println!("    input {}: {bound}", input.name);
        }
        if let Some(ret) = &sig.return_bound {
            println!("    return: {ret}");
        }
    }
    for zfn in &domain.zfns {
        let ret = zfn.return_bound.as_deref().unwrap_or("_");
        let scope = if zfn.is_local { "local" } else { "upstream" };
        println!(
            "  zfn {} -> {ret} [{scope}{}]",
            zfn.name,
            if zfn.holes > 0 {
                format!(", {} hole(s)", zfn.holes)
            } else {
                String::new()
            }
        );
    }
    if !domain.macros.is_empty() {
        println!("  macros: {}", domain.macros.join(", "));
    }
    for att in &domain.attachments {
        println!("  attachment {} -> {}", att.adapter, att.target);
    }
}

/// Render a `find-by-type` result for terminal output.
fn print_search(result: &FindByTypeResult) {
    if result.items.is_empty() {
        println!("No matching DTT functions found.");
        return;
    }
    for entry in &result.items {
        let params: Vec<String> = entry
            .params
            .iter()
            .map(|p| format!("{}: {}", p.name, p.bound))
            .collect();
        let ret = entry
            .return_bound
            .as_deref()
            .or(entry.return_domain.as_deref())
            .unwrap_or("_");
        let scope = if entry.is_local { "local" } else { "upstream" };
        println!(
            "[{}] {} ({}) ({}) -> {ret}",
            entry.kind,
            entry.name,
            scope,
            params.join(", ")
        );
    }
    if result.total > result.items.len() {
        println!(
            "showing {} of {} match(es); raise --limit to see more",
            result.items.len(),
            result.total
        );
    }
}

/// `cargo du-t3 list-program [--file <f>] [--module <m>] [--kind <k>] [--json]`
pub(crate) fn run_list_program(rest: &[OsString]) -> ExitCode {
    let args = match parse_query_args(rest, "list-program") {
        Ok(args) => args,
        Err(err) => {
            eprintln!("[dtt] {err}");
            return ExitCode::from(2);
        }
    };
    if let Err(code) = reject_positionals(&args, "list-program") {
        return code;
    }
    let service = WorkspaceService::new(args.project_dir);
    let result = match service.list_program(
        args.file.as_deref(),
        args.module.as_deref(),
        args.kind.as_deref(),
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
    print_program(&result);
    ExitCode::SUCCESS
}

/// `cargo du-t3 list-domain <domain> [--json]`
pub(crate) fn run_list_domain(rest: &[OsString]) -> ExitCode {
    let args = match parse_query_args(rest, "list-domain") {
        Ok(args) => args,
        Err(err) => {
            eprintln!("[dtt] {err}");
            return ExitCode::from(2);
        }
    };
    if args.positionals.len() != 1 {
        eprintln!("[dtt] usage: cargo du-t3 list-domain <domain> [--json]");
        return ExitCode::from(2);
    }
    let service = WorkspaceService::new(args.project_dir);
    let result: DomainDetail = match service
        .list_domain(&args.positionals[0], args.package.as_deref())
    {
        Ok(result) => result,
        Err(err) => {
            eprintln!("[dtt] {err}");
            return ExitCode::from(1);
        }
    };
    if args.json {
        return print_json(&result);
    }
    print_domain(&result);
    ExitCode::SUCCESS
}

/// `cargo du-t3 find-by-type [--returns <text>] [--takes <text>] [--file <f>] [--limit N] [--json]`
pub(crate) fn run_find_by_type(rest: &[OsString]) -> ExitCode {
    let args = match parse_query_args(rest, "find-by-type") {
        Ok(args) => args,
        Err(err) => {
            eprintln!("[dtt] {err}");
            return ExitCode::from(2);
        }
    };
    if let Err(code) = reject_positionals(&args, "find-by-type") {
        return code;
    }
    let service = WorkspaceService::new(args.project_dir);
    let limit = args.limit.unwrap_or(50);
    let result = match service.find_by_type(
        args.returns.as_deref(),
        args.takes.as_deref(),
        args.file.as_deref(),
        limit,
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
    print_search(&result);
    ExitCode::SUCCESS
}

/// `cargo du-t3 show-definition <name> [--json]`
pub(crate) fn run_show_definition(rest: &[OsString]) -> ExitCode {
    let args = match parse_query_args(rest, "show-definition") {
        Ok(args) => args,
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
        Ok(result) => result,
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
    for import in &result.imports {
        println!("{import}");
    }
    println!("{}", result.source);
    ExitCode::SUCCESS
}

/// `cargo du-t3 suggest-arms <domain> [--json]`
pub(crate) fn run_suggest_arms(rest: &[OsString]) -> ExitCode {
    let args = match parse_query_args(rest, "suggest-arms") {
        Ok(args) => args,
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
        Ok(result) => result,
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

/// `cargo du-t3 inspect-goal <file:line:col> [--json]`
pub(crate) fn run_inspect_goal(rest: &[OsString]) -> ExitCode {
    let args = match parse_query_args(rest, "inspect-goal") {
        Ok(args) => args,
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
        Ok(result) => result,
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
                    println!("  - ?{name} ({}): {}", info.goal.direct.join(" + "), info.owner);
                }
            }
        }
        None => println!("No DTT function at {file}:{line}:{col}."),
    }
    ExitCode::SUCCESS
}
