//! Layer 4 in-process MCP tests: the official `rmcp` client against
//! `du_t3_mcp::DttMcpServer` over `tokio::io::duplex`.

#![cfg(feature = "driver")]
#![cfg_attr(feature = "driver", feature(rustc_private))]

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use du_t3_driver::service::WorkspaceService;
use du_t3_mcp::new_server;
use rmcp::model::CallToolRequestParams;
use rmcp::service::RunningService;
use rmcp::{RoleClient, ServiceExt};
use serde_json::{json, Value};

/// The workspace root.
fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .expect("workspace root")
        .to_path_buf()
}

/// A unique temporary directory.
fn unique_temp_dir(tag: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!(
        "du-t3-{tag}-{}-{stamp}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).expect("create temp fixture dir");
    dir
}

/// The clean fixture program.
const CLEAN_SOURCE: &str = r#"
du_t3::setup!();
use du_t3::std::{TBool, TNat, TVec};

du_t3::program! {
    /// A small local inductive domain.
    zenum Shape {
        Dot,
        Line<N: TNat::Value>,
    }

    /// A stateful local record with a type-level tag, a const, and methods.
    zstruct Config {
        type Tag: TBool::Value;
        const LIMIT: usize;
        fn label() -> &'static str;
        fn bump(&mut self, by: usize) -> usize {
            by
        }
    }

    /// A first-class unary signature.
    decl zfn Step {} <N: TNat::Value> -> TNat::Value;

    /// Doubling on Peano numerals.
    zfn Double<N: TNat::Value>: TNat::Value {
        use TNat::intro::*;
        match N {
            TNat::Zero => TNat::Zero,
            TNat::Succ<K: TNat::Value> => TNat::Succ<TNat::Succ<Double<K>>>,
        }
    }

    /// An implementation of the `Step` signature via a Pi attachment.
    zfn StepImpl<N: TNat::Value>: TNat::Value {
        TNat::Succ<N>
    }
    impl zfn Step {} <N> for StepImpl<N>;

    /// The length of a `du_t3::std::TVec`, matching an indexed upstream domain.
    zfn VLen<T: Type, V: TVec::Value<T>>: TNat::Value {
        use du_t3::std::TVec::intro::*;
        match V as TVec::Value<T, N: TNat::Value = V::N> {
            VNil<T> => TNat::Zero,
            VCons<T, Head: OfType<T>, Tail: TVec::Value<T>> =>
                TNat::Succ<VLen<T, Tail>>,
        }
    }
}
"#;

/// The same program without the `Succ` arm of `Double`.
const BROKEN_SOURCE: &str = r#"
du_t3::setup!();
use du_t3::std::{TBool, TNat, TVec};

du_t3::program! {
    /// A small local inductive domain.
    zenum Shape {
        Dot,
        Line<N: TNat::Value>,
    }

    /// A first-class unary signature.
    decl zfn Step {} <N: TNat::Value> -> TNat::Value;

    /// Doubling on Peano numerals — the `Succ` arm is deliberately missing.
    zfn Double<N: TNat::Value>: TNat::Value {
        use TNat::intro::*;
        match N {
            TNat::Zero => TNat::Zero,
        }
    }
}
"#;

/// A temporary Cargo project depending on the workspace `du-t3` facade.
struct McpFixture {
    root: PathBuf,
}

impl McpFixture {
    /// Create the fixture with a clean source file.
    fn new(tag: &str) -> Self {
        let root = unique_temp_dir(tag);
        fs::create_dir_all(root.join("src")).expect("create fixture src");
        let du_t3_dir = workspace_root().join("crates/du-t3");
        let manifest = format!(
            "[package]\n\
             name = \"mcp_fixture\"\n\
             version = \"0.0.0\"\n\
             edition = \"2024\"\n\
             \n\
             [workspace]\n\
             \n\
             [dependencies]\n\
             du-t3 = {{ path = \"{}\" }}\n",
            du_t3_dir.display()
        );
        fs::write(root.join("Cargo.toml"), manifest).expect("write fixture manifest");
        fs::write(root.join("src/lib.rs"), CLEAN_SOURCE).expect("write fixture source");
        let lock = workspace_root().join("Cargo.lock");
        if lock.is_file() {
            fs::copy(lock, root.join("Cargo.lock")).expect("copy workspace Cargo.lock");
        }
        let toolchain = workspace_root().join("rust-toolchain.toml");
        if toolchain.is_file() {
            fs::copy(toolchain, root.join("rust-toolchain.toml"))
                .expect("copy workspace rust-toolchain.toml");
        }
        Self { root }
    }

    /// The project directory.
    fn project_dir(&self) -> &Path {
        &self.root
    }

    /// The source file path.
    fn source_path(&self) -> PathBuf {
        self.root.join("src/lib.rs")
    }

    /// Replace the fixture source.
    fn write_source(&self, source: &str) {
        fs::write(self.source_path(), source).expect("rewrite fixture source");
    }
}

impl Drop for McpFixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// Call one tool and decode its JSON text payload.
async fn call_json(
    client: &RunningService<RoleClient, ()>,
    name: &str,
    arguments: Value,
) -> Value {
    let params = CallToolRequestParams::new(name.to_string())
        .with_arguments(arguments.as_object().cloned().expect("object arguments"));
    let result = client.call_tool(params).await.expect("tool call succeeds");
    assert!(
        !result.is_error.unwrap_or(false),
        "tool `{name}` returned an error: {result:?}"
    );
    let text = result
        .content
        .first()
        .and_then(|content| content.as_text())
        .map(|text| text.text.clone())
        .unwrap_or_else(|| panic!("tool `{name}` returned no text content: {result:?}"));
    let value: Value = serde_json::from_str(&text)
        .unwrap_or_else(|err| panic!("tool `{name}` returned invalid JSON ({err}): {text}"));
    assert!(
        value.get("elapsed_ms").and_then(Value::as_u64).is_some(),
        "tool `{name}` response missing numeric `elapsed_ms`: {text}"
    );
    value
}

/// Call one tool and return the raw result (allowing error results).
async fn call_raw(
    client: &RunningService<RoleClient, ()>,
    name: &str,
    arguments: Value,
) -> rmcp::model::CallToolResult {
    let params = CallToolRequestParams::new(name.to_string())
        .with_arguments(arguments.as_object().cloned().expect("object arguments"));
    client.call_tool(params).await.expect("tool call completes")
}

/// The thirteen tool names the server must advertise.
const TOOL_NAMES: [&str; 13] = [
    "check",
    "list_holes",
    "inspect_hole",
    "fill_holes",
    "list_program",
    "list_domain",
    "find_by_type",
    "show_definition",
    "suggest_arms",
    "inspect_goal",
    "eval",
    "check_eq",
    "cargo_verify",
];

/// Serve `DttMcpServer` over a duplex pipe and drive all tools with the
/// official `rmcp` client, including live on-disk edit persistence.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn mcp_in_process_duplex_all_tools() {
    let fixture = McpFixture::new("mcp-duplex");
    let service = WorkspaceService::new(fixture.project_dir().to_path_buf());
    let server = new_server(service);

    let (server_transport, client_transport) = tokio::io::duplex(8 * 1024 * 1024);
    let server_task = tokio::spawn(async move {
        let running = server.serve(server_transport).await?;
        running.waiting().await?;
        Ok::<(), Box<dyn std::error::Error + Send + Sync>>(())
    });

    let client = ().serve(client_transport).await.expect("connect client");

    let tools = client.list_tools(None).await.expect("list tools");
    let names: Vec<String> = tools
        .tools
        .iter()
        .map(|tool| tool.name.to_string())
        .collect();
    assert_eq!(names.len(), TOOL_NAMES.len(), "unexpected tool count: {names:?}");
    for expected in TOOL_NAMES {
        assert!(
            names.iter().any(|name| name == expected),
            "missing tool `{expected}` in {names:?}"
        );
    }
    for name in &names {
        assert!(
            TOOL_NAMES.contains(&name.as_str()),
            "unexpected advertised tool `{name}` in {names:?}"
        );
    }

    let program = call_json(&client, "list_program", json!({})).await;
    assert_eq!(program["crate_name"], "mcp_fixture");
    assert!(program["counts"]["zenums"].as_u64().unwrap_or(0) >= 1);
    assert!(program["counts"]["zstructs"].as_u64().unwrap_or(0) >= 1);
    assert!(program["counts"]["decl_zfns"].as_u64().unwrap_or(0) >= 1);
    let items = program["items"].as_array().expect("program items");
    for expected in ["Shape", "Config", "Step", "Double", "StepImpl", "VLen"] {
        assert!(
            items.iter().any(|item| item["name"]
                .as_str()
                .is_some_and(|name| name.ends_with(expected))),
            "missing `{expected}` in {program:#?}"
        );
    }
    assert!(
        !items.iter().any(|item| item["name"]
            .as_str()
            .is_some_and(|name| name.ends_with("ExprKind"))),
        "kernel meta-domain `Dtt::ExprKind` must be excluded: {program:#?}"
    );

    let expr_kind = call_raw(
        &client,
        "suggest_arms",
        json!({ "domain": "ExprKind" }),
    )
    .await;
    assert_eq!(
        expr_kind.is_error,
        Some(true),
        "kernel meta-domain `ExprKind` must be excluded from suggest_arms: {expr_kind:#?}"
    );

    let config = call_json(&client, "list_domain", json!({ "domain": "Config" })).await;
    assert_eq!(config["kind"], json!("zstruct"));
    assert_eq!(config["has_dyn_trait"], json!(true));
    assert!(
        config["items"]
            .as_array()
            .is_some_and(|items| items.iter().any(|item| item["name"] == "Tag")),
        "Config items missing Tag: {config:#?}"
    );
    let step = call_json(&client, "list_domain", json!({ "domain": "Step" })).await;
    assert_eq!(step["kind"], json!("decl_zfn"));
    assert!(
        step["pi_signature"]["inputs"]
            .as_array()
            .is_some_and(|inputs| inputs.iter().any(|i| i["name"] == "N")),
        "Step pi signature missing N: {step:#?}"
    );
    assert!(
        step["attachments"]
            .as_array()
            .is_some_and(|atts| atts.iter().any(|att| att["target"]
                .as_str()
                .is_some_and(|target| target.ends_with("StepImpl")))),
        "Step attachment missing StepImpl: {step:#?}"
    );
    let tnat = call_json(&client, "list_domain", json!({ "domain": "TNat" })).await;
    assert_eq!(tnat["kind"], json!("zenum"));
    assert!(
        tnat["constructors"]
            .as_array()
            .is_some_and(|ctors| ctors.iter().any(|ctor| ctor["name"] == "Succ")),
        "upstream TNat domain missing Succ: {tnat:#?}"
    );

    let found = call_json(
        &client,
        "find_by_type",
        json!({ "returns": "TNat", "takes": "TNat" }),
    )
    .await;
    assert!(
        found["items"].as_array().is_some_and(|entries| entries
            .iter()
            .any(|entry| entry["name"]
                .as_str()
                .is_some_and(|name| name.ends_with("Double")))),
        "find_by_type missing Double: {found:#?}"
    );

    let clean = call_json(&client, "check", json!({})).await;
    assert_eq!(clean["ok"], Value::Bool(true), "clean check failed: {clean:#?}");
    assert_eq!(clean["diagnostics"], json!([]));
    assert_eq!(clean["holes_summary"]["total"], json!(0));

    fixture.write_source(BROKEN_SOURCE);
    let broken = call_json(&client, "check", json!({})).await;
    assert_eq!(broken["ok"], Value::Bool(false), "broken check passed: {broken:#?}");
    let diagnostics = broken["diagnostics"].as_array().expect("diagnostics");
    let missing = diagnostics
        .iter()
        .find(|diag| diag["kind"] == "missing_match_arm")
        .unwrap_or_else(|| panic!("missing MissingMatchArm diagnostic: {broken:#?}"));
    assert!(
        missing["message"]
            .as_str()
            .is_some_and(|message| message.contains("Succ")),
        "missing-arm message should name `Succ`: {missing:#?}"
    );
    let skeleton = missing["suggestion"]["replacement"]
        .as_str()
        .unwrap_or_else(|| panic!("missing paste-ready arm skeleton: {missing:#?}"));
    assert!(
        skeleton.contains("Succ"),
        "paste-ready arm skeleton should mention `Succ`: {skeleton}"
    );

    fixture.write_source(CLEAN_SOURCE);
    let restored = call_json(&client, "check", json!({})).await;
    assert_eq!(
        restored["ok"],
        Value::Bool(true),
        "restoring the clean source should pass again: {restored:#?}"
    );

    let imports = json!(["use du_t3::std::TNat;"]);
    let normalized = call_json(
        &client,
        "eval",
        json!({
            "expr": "TNat::Add<TNat::lit!(2), TNat::lit!(3)>",
            "imports": imports,
        }),
    )
    .await;
    assert_eq!(normalized["ok"], Value::Bool(true), "normalize failed: {normalized:#?}");
    assert!(
        normalized["normalized"]
            .as_str()
            .is_some_and(|text| text.contains("TNat::lit!(5)")),
        "expected `TNat::lit!(5)` in {normalized:#?}"
    );
    assert!(
        normalized["inferred_type"]
            .as_str()
            .is_some_and(|text| text.contains("TNat::AsType")),
        "expected `TNat::AsType` in {normalized:#?}"
    );

    let equal = call_json(
        &client,
        "check_eq",
        json!({
            "lhs": "TNat::Add<TNat::lit!(2), TNat::lit!(3)>",
            "rhs": "TNat::lit!(5)",
            "imports": imports,
        }),
    )
    .await;
    assert_eq!(equal["ok"], Value::Bool(true), "check_eq failed: {equal:#?}");
    assert_eq!(equal["equal"], Value::Bool(true), "2 + 3 should equal 5: {equal:#?}");

    let unequal = call_json(
        &client,
        "check_eq",
        json!({
            "lhs": "TNat::lit!(2)",
            "rhs": "TNat::lit!(3)",
            "imports": imports,
        }),
    )
    .await;
    assert_eq!(unequal["ok"], Value::Bool(true), "check_eq failed: {unequal:#?}");
    assert_eq!(unequal["equal"], Value::Bool(false), "2 should not equal 3: {unequal:#?}");

    let arms = call_json(&client, "suggest_arms", json!({ "domain": "TVec" })).await;
    assert!(
        arms["domain"].as_str().is_some_and(|name| name.ends_with("Vec")),
        "unexpected Vec domain: {arms:#?}"
    );
    let arm_list = arms["arms"].as_array().expect("arm list");
    for ctor in ["VNil", "VCons"] {
        assert!(
            arm_list
                .iter()
                .any(|arm| arm.as_str().is_some_and(|text| text.contains(ctor))),
            "missing `{ctor}` arm in {arms:#?}"
        );
    }

    let double_line = CLEAN_SOURCE
        .lines()
        .position(|line| line.contains("Double<K>"))
        .expect("Double body line")
        + 1;
    let goal = call_json(
        &client,
        "inspect_goal",
        json!({
            "file": fixture.source_path().display().to_string(),
            "line": double_line,
            "col": 1,
        }),
    )
    .await;
    assert!(
        goal["enclosing_fn"]
            .as_str()
            .is_some_and(|name| name.ends_with("Double")),
        "expected the Double goal in {goal:#?}"
    );
    assert!(
        goal["return_bound"]
            .as_str()
            .is_some_and(|bound| bound.contains("TNat::Value")),
        "expected the Nat return bound in {goal:#?}"
    );

    let verified = call_json(
        &client,
        "cargo_verify",
        json!({ "mode": "check", "timeout_secs": 300 }),
    )
    .await;
    assert_eq!(verified["ok"], json!(true), "cargo_verify check failed: {verified:#?}");
    assert_eq!(verified["exit_code"], json!(0));

    client.cancel().await.expect("cancel client");
    server_task.await.expect("join server task").expect("server ok");
}

/// Parallel MCP tool calls on the live duplex server must serialize on the
/// process-wide compiler lock and all succeed without corrupting one another.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn mcp_concurrent_tool_calls_serialize() {
    let fixture = McpFixture::new("mcp-concurrent");
    let service = WorkspaceService::new(fixture.project_dir().to_path_buf());
    let server = new_server(service);

    let (server_transport, client_transport) = tokio::io::duplex(8 * 1024 * 1024);
    let server_task = tokio::spawn(async move {
        let running = server.serve(server_transport).await?;
        running.waiting().await?;
        Ok::<(), Box<dyn std::error::Error + Send + Sync>>(())
    });

    let client = ().serve(client_transport).await.expect("connect client");

    let warm = call_json(&client, "list_program", json!({})).await;
    assert_eq!(warm["crate_name"], "mcp_fixture");

    let imports = json!(["use du_t3::std::TNat;"]);
    let (normalized, equal, checked) = tokio::join!(
        call_json(
            &client,
            "eval",
            json!({
                "expr": "TNat::Add<TNat::lit!(2), TNat::lit!(3)>",
                "imports": imports,
            }),
        ),
        call_json(
            &client,
            "check_eq",
            json!({
                "lhs": "TNat::Add<TNat::lit!(2), TNat::lit!(3)>",
                "rhs": "TNat::lit!(5)",
                "imports": imports,
            }),
        ),
        call_json(&client, "check", json!({})),
    );

    assert_eq!(normalized["ok"], Value::Bool(true), "concurrent eval failed: {normalized:#?}");
    assert_eq!(equal["ok"], Value::Bool(true), "concurrent check_eq failed: {equal:#?}");
    assert_eq!(equal["equal"], Value::Bool(true), "concurrent equality failed: {equal:#?}");
    assert_eq!(checked["ok"], Value::Bool(true), "concurrent check failed: {checked:#?}");

    client.cancel().await.expect("cancel client");
    server_task.await.expect("join server task").expect("server ok");
}

/// A syntactically valid but unresolvable type expression must come back as a
/// structured `ok: false` result carrying the captured compiler diagnostic,
/// never as a success with an `{errors}` placeholder or internal panic.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn mcp_eval_unresolved_type_reports_error() {
    let fixture = McpFixture::new("mcp-unresolved");
    let service = WorkspaceService::new(fixture.project_dir().to_path_buf());
    let server = new_server(service);

    let (server_transport, client_transport) = tokio::io::duplex(8 * 1024 * 1024);
    let server_task = tokio::spawn(async move {
        let running = server.serve(server_transport).await?;
        running.waiting().await?;
        Ok::<(), Box<dyn std::error::Error + Send + Sync>>(())
    });

    let client = ().serve(client_transport).await.expect("connect client");

    for expr in ["NonExistentDomain::Foo", "this is not a type"] {
        let normalized = call_json(&client, "eval", json!({ "expr": expr })).await;
        assert_eq!(
            normalized["ok"],
            Value::Bool(false),
            "unresolved type should not normalize successfully: {normalized:#?}"
        );
        assert!(
            normalized["normalized"].is_null(),
            "unresolved type must not report a normal form: {normalized:#?}"
        );
        let error = normalized["error"]
            .as_str()
            .expect("unresolved type must carry a compiler diagnostic");
        assert!(!error.trim().is_empty());
        assert!(
            !error.contains("panicked inside the compiler pass"),
            "fatal compiler errors must be reported cleanly, got: {error}"
        );
    }

    client.cancel().await.expect("cancel client");
    server_task.await.expect("join server task").expect("server ok");
}

/// Exact hole views, paginated listing, deep inspection, matchable bindings,
/// and batch filling across direct, match-arm, block, struct-literal, nested,
/// and cross-fn reused `?name` holes.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn mcp_named_typed_holes_tools_exact() {
    use du_t3_driver::service::{GoalView, HoleContextEntry};

    const HOLES_SOURCE: &str = r#"
du_t3::setup!();
use du_t3::std::{TBool, TNat, TPair};

du_t3::program! {
    use zfn TNat::Add as _;

    zfn Direct<N: TNat::Value>: TNat::Value {
        ?rhs
    }

    zfn OtherDirect<B: TBool::Value>: TBool::Value {
        ?rhs
    }

    zfn Step<A: TNat::Value, B: TNat::Value>: TNat::Value {
        match A {
            TNat::Zero => ?base,
            TNat::Succ<P: TNat::Value> => TNat::Add<?lhs, B>,
        }
    }

    zfn PairHole<U: Unit::Value>: TPair::Value<TNat::AsType, TBool::AsType> {
        TPair::Value<TNat::AsType, TBool::AsType> {
            type Fst = ?fst;
            type Snd = TBool::True;
        }
    }
}
"#;

    let fixture = McpFixture::new("mcp-holes");
    fixture.write_source(HOLES_SOURCE);
    let service = WorkspaceService::new(fixture.project_dir().to_path_buf());

    let views = service.hole_views(None).expect("hole views");
    let direct = &views["Direct::rhs"];
    assert_eq!(direct.name, "rhs");
    assert_eq!(direct.owner, "Direct");
    assert_eq!(
        direct.goal,
        GoalView {
            direct: vec!["du_t3::std::TNat::Value".into()],
            indirect: vec![],
        }
    );
    assert_eq!(direct.suggestions.in_scope, vec!["N"]);
    assert_eq!(
        direct.context,
        vec![HoleContextEntry {
            name: "N".into(),
            bounds: vec!["du_t3::std::TNat::Value".into()],
            zenum_domain: Some("du_t3::std::TNat".into()),
        }]
    );
    let crate_keys: Vec<String> = views.keys().cloned().collect();
    assert_eq!(
        crate_keys,
        vec![
            "Direct::rhs",
            "OtherDirect::rhs",
            "PairHole::fst",
            "Step::base",
            "Step::lhs",
        ]
    );
    assert_eq!(
        views["PairHole::fst"].goal,
        GoalView {
            direct: vec!["du_t3::OfType<du_t3::std::TNat::AsType>".into()],
            indirect: vec![],
        }
    );
    assert_eq!(
        views["Step::lhs"].goal,
        GoalView {
            direct: vec!["du_t3::std::TNat::Value".into()],
            indirect: vec!["du_t3::std::TNat::Add<?lhs, B>: NormalForm".into()],
        }
    );
    assert_eq!(
        views["Step::lhs"].context,
        vec![
            HoleContextEntry {
                name: "B".into(),
                bounds: vec!["du_t3::std::TNat::Canonical".into()],
                zenum_domain: Some("du_t3::std::TNat".into()),
            },
            HoleContextEntry {
                name: "P".into(),
                bounds: vec!["du_t3::std::TNat::Canonical".into()],
                zenum_domain: Some("du_t3::std::TNat".into()),
            },
        ]
    );

    let server = new_server(service);
    let (server_transport, client_transport) = tokio::io::duplex(8 * 1024 * 1024);
    let server_task = tokio::spawn(async move {
        let running = server.serve(server_transport).await?;
        running.waiting().await?;
        Ok::<(), Box<dyn std::error::Error + Send + Sync>>(())
    });
    let client = ().serve(client_transport).await.expect("connect client");

    let hidden = call_json(&client, "check", json!({})).await;
    assert_eq!(hidden["ok"], json!(false));
    assert_eq!(hidden["holes_summary"]["total"], json!(5));
    assert!(
        hidden["diagnostics"]
            .as_array()
            .is_some_and(|diags| !diags.iter().any(|d| d["kind"] == "typed_hole")),
        "typed-hole diagnostics must be hidden by default: {hidden:#?}"
    );
    let shown = call_json(&client, "check", json!({ "include_holes": true })).await;
    assert_eq!(
        shown["diagnostics"]
            .as_array()
            .map(|diags| diags.iter().filter(|d| d["kind"] == "typed_hole").count()),
        Some(5)
    );

    let listed = call_json(&client, "list_holes", json!({})).await;
    assert_eq!(listed["total"], json!(5));
    let entries = listed["holes"].as_array().expect("hole list");
    assert_eq!(entries.len(), 5);
    let page = call_json(&client, "list_holes", json!({ "limit": 2, "offset": 1 })).await;
    assert_eq!(page["total"], json!(5));
    assert_eq!(page["holes"].as_array().map(Vec::len), Some(2));
    let filtered = call_json(&client, "list_holes", json!({ "owner": "Step" })).await;
    assert_eq!(filtered["total"], json!(2));

    let inspected = call_json(&client, "inspect_hole", json!({ "hole": "Step::lhs" })).await;
    assert_eq!(inspected["key"], json!("Step::lhs"));
    assert_eq!(inspected["goal"]["direct"], json!(["du_t3::std::TNat::Value"]));
    assert!(
        inspected["matchable_bindings"]
            .as_array()
            .is_some_and(|bindings| bindings.iter().any(|b| b["name"] == "B")),
        "inspect_hole missing matchable binding B: {inspected:#?}"
    );
    let ambiguous = call_raw(&client, "inspect_hole", json!({ "hole": "rhs" })).await;
    assert_eq!(ambiguous.is_error, Some(true), "ambiguous hole name must error");

    let filled = call_json(
        &client,
        "fill_holes",
        json!({ "fills": [{ "hole": "Step::lhs", "expr": "P" }] }),
    )
    .await;
    assert_eq!(filled["typechecks"], Value::Bool(true));
    assert_eq!(filled["applied"], Value::Bool(false));
    assert!(
        !filled["remaining_holes_in_touched_files"]
            .as_object()
            .expect("remaining holes")
            .contains_key("Step::lhs"),
        "Step::lhs should be resolved: {filled:#?}"
    );

    let batch = call_json(
        &client,
        "fill_holes",
        json!({
            "fills": {
                "Direct::rhs": "N",
                "Step::lhs": "P",
                "PairHole::fst": "TNat::Zero",
            }
        }),
    )
    .await;
    assert_eq!(batch["typechecks"], Value::Bool(true), "batch fill failed: {batch:#?}");
    assert_eq!(batch["fills"].as_array().map(Vec::len), Some(3));

    let stringified = call_json(
        &client,
        "fill_holes",
        json!({ "fills": "[{\"hole\": \"Step::lhs\", \"expr\": \"P\"}]" }),
    )
    .await;
    assert_eq!(
        stringified["typechecks"],
        Value::Bool(true),
        "stringified fills must decode: {stringified:#?}"
    );

    let rejected = call_json(
        &client,
        "fill_holes",
        json!({ "fills": [{ "hole": "Direct::rhs", "expr": "TBool::True" }] }),
    )
    .await;
    assert_eq!(rejected["typechecks"], Value::Bool(false));
    assert!(
        rejected["errors"].as_array().is_some_and(|errors| !errors.is_empty()),
        "type-mismatched fill must report errors: {rejected:#?}"
    );

    let def = call_json(&client, "show_definition", json!({ "name": "Step" })).await;
    assert_eq!(def["kind"], "zfn");
    assert!(
        def["source"]
            .as_str()
            .is_some_and(|s| s.contains("zfn Step<A: TNat::Value, B: TNat::Value>")),
        "unexpected show_definition output: {def:#?}"
    );
    assert!(
        def["imports"]
            .as_array()
            .is_some_and(|imports| imports.iter().any(|i| i == "use zfn TNat::Add as _;")),
        "show_definition must include enclosing program imports: {def:#?}"
    );

    let program = call_json(&client, "list_program", json!({})).await;
    assert_eq!(program["counts"]["holes"], json!(5));

    client.cancel().await.expect("cancel client");
    server_task.await.expect("join server task").expect("server ok");
}

/// `cargo_verify` must report the clean fixture's successful Cargo run and,
/// after a source edit, the broken fixture's failing run with its exit code
/// and stderr tail — the authoritative end-of-iteration verification.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn mcp_cargo_verify_reports_clean_and_broken() {
    let fixture = McpFixture::new("mcp-cargo-verify");
    let service = WorkspaceService::new(fixture.project_dir().to_path_buf());
    let server = new_server(service);

    let (server_transport, client_transport) = tokio::io::duplex(8 * 1024 * 1024);
    let server_task = tokio::spawn(async move {
        let running = server.serve(server_transport).await?;
        running.waiting().await?;
        Ok::<(), Box<dyn std::error::Error + Send + Sync>>(())
    });

    let client = ().serve(client_transport).await.expect("connect client");

    let clean = call_json(
        &client,
        "cargo_verify",
        json!({ "mode": "check", "timeout_secs": 300 }),
    )
    .await;
    assert_eq!(clean["ok"], Value::Bool(true), "clean cargo_verify failed: {clean:#?}");
    assert_eq!(clean["exit_code"], json!(0));

    fixture.write_source(BROKEN_SOURCE);
    let broken = call_json(
        &client,
        "cargo_verify",
        json!({ "mode": "check", "timeout_secs": 300 }),
    )
    .await;
    assert_eq!(broken["ok"], Value::Bool(false), "broken cargo_verify passed: {broken:#?}");
    assert!(
        broken["exit_code"].as_i64().is_some_and(|code| code != 0),
        "broken cargo check must exit non-zero: {broken:#?}"
    );
    assert!(
        broken["stderr_tail"]
            .as_str()
            .is_some_and(|text| text.contains("E0046") && text.contains("Succ")),
        "broken stderr tail must carry the E0046 missing-`Succ` diagnostic: {broken:#?}"
    );

    client.cancel().await.expect("cancel client");
    server_task.await.expect("join server task").expect("server ok");
}
