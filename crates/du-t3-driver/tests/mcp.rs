//! Layer 4 MCP tests: the official `rmcp` client against the in-process
//! `DttMcpServer` over `tokio::io::duplex`, and against the real
//! `cargo-du-t3` binary over stdio child-process pipes.

#![cfg(feature = "driver")]
#![cfg_attr(feature = "driver", feature(rustc_private))]

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use du_t3_driver::mcp::new_server;
use du_t3_driver::service::WorkspaceService;
use rmcp::model::CallToolRequestParams;
use rmcp::service::RunningService;
use rmcp::transport::TokioChildProcess;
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
        Line<N: TNat::AsTrait>,
    }

    /// A stateful local record with a type-level tag, a const, and methods.
    zstruct Config {
        type Tag: TBool::AsTrait;
        const LIMIT: usize;
        fn label() -> &'static str;
        fn bump(&mut self, by: usize) -> usize {
            by
        }
    }

    /// A first-class unary signature.
    decl zfn Step<N: TNat::AsTrait>: TNat::AsTrait;

    /// Doubling on Peano numerals.
    zfn Double<N: TNat::AsTrait>: TNat::AsTrait {
        use TNat::intro::*;
        match N {
            TNat::Zero => TNat::Zero,
            TNat::Succ<K: TNat::AsTrait> => TNat::Succ<TNat::Succ<Double::Call<K>>>,
        }
    }

    /// An implementation of the `Step` signature via ad-hoc attachment.
    zfn StepImpl<N: TNat::AsTrait>: TNat::AsTrait {
        TNat::Succ<N>
    }
    impl<N: TNat::AsTrait> StepImpl<N> as Step(N);

    /// The length of a `du_t3::std::TVec`, matching an indexed upstream domain.
    zfn VLen<T: Type, V: TVec::AsTrait<T>>: TNat::AsTrait {
        use du_t3::std::TVec::intro::*;
        match V as TVec::AsTrait<T, N: TNat::AsTrait = V::N> {
            VNil<T> => TNat::Zero,
            VCons<T, Head: TypeCheck<T>, Tail: TVec::AsTrait<T>> =>
                TNat::Succ<VLen::Call<T, Tail>>,
        }
    }
}
"#;

/// The same program with the `Succ` arm of `Double` removed.
const BROKEN_SOURCE: &str = r#"
du_t3::setup!();
use du_t3::std::{TBool, TNat, TVec};

du_t3::program! {
    /// A small local inductive domain.
    zenum Shape {
        Dot,
        Line<N: TNat::AsTrait>,
    }

    /// A stateful local record with a type-level tag, a const, and methods.
    zstruct Config {
        type Tag: TBool::AsTrait;
        const LIMIT: usize;
        fn label() -> &'static str;
        fn bump(&mut self, by: usize) -> usize {
            by
        }
    }

    /// A first-class unary signature.
    decl zfn Step<N: TNat::AsTrait>: TNat::AsTrait;

    /// Doubling on Peano numerals — the `Succ` arm is deliberately missing.
    zfn Double<N: TNat::AsTrait>: TNat::AsTrait {
        use TNat::intro::*;
        match N {
            TNat::Zero => TNat::Zero,
        }
    }

    /// An implementation of the `Step` signature via ad-hoc attachment.
    zfn StepImpl<N: TNat::AsTrait>: TNat::AsTrait {
        TNat::Succ<N>
    }
    impl<N: TNat::AsTrait> StepImpl<N> as Step(N);

    /// The length of a `du_t3::std::TVec`, matching an indexed upstream domain.
    zfn VLen<T: Type, V: TVec::AsTrait<T>>: TNat::AsTrait {
        use du_t3::std::TVec::intro::*;
        match V as TVec::AsTrait<T, N: TNat::AsTrait = V::N> {
            VNil<T> => TNat::Zero,
            VCons<T, Head: TypeCheck<T>, Tail: TVec::AsTrait<T>> =>
                TNat::Succ<VLen::Call<T, Tail>>,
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

    /// The dedicated Cargo target directory.
    fn target_dir(&self) -> PathBuf {
        self.root.join("target")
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
    serde_json::from_str(&text)
        .unwrap_or_else(|err| panic!("tool `{name}` returned invalid JSON ({err}): {text}"))
}

/// The nine tool names the server must advertise.
const TOOL_NAMES: [&str; 9] = [
    "list_program",
    "check_crate",
    "eval",
    "check_eq",
    "suggest_arms",
    "inspect_goal",
    "du_t3_holes",
    "show_definition",
    "fill_hole",
];

/// Serve `DttMcpServer` over a duplex pipe and drive all six tools with the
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
    for expected in TOOL_NAMES {
        assert!(
            names.iter().any(|name| name == expected),
            "missing tool `{expected}` in {names:?}"
        );
    }

    let program = call_json(&client, "list_program", json!({})).await;
    assert_eq!(program["crate_name"], "mcp_fixture");
    let zenums = program["zenums"].as_array().expect("zenum list");
    assert!(
        zenums
            .iter()
            .any(|zenum| zenum["name"].as_str().is_some_and(|name| name.ends_with("Shape"))),
        "local zenum missing from {program:#?}"
    );
    assert!(
        !zenums
            .iter()
            .any(|zenum| zenum["name"].as_str().is_some_and(|name| name.ends_with("ExprKind"))),
        "kernel meta-domain `Dtt::ExprKind` must be excluded from list_program: {program:#?}"
    );
    let expr_kind_arms = client
        .call_tool(CallToolRequestParams::new("suggest_arms").with_arguments(
            json!({ "domain": "ExprKind" })
                .as_object()
                .cloned()
                .unwrap(),
        ))
        .await
        .expect("call suggest_arms on ExprKind");
    assert_eq!(
        expr_kind_arms.is_error,
        Some(true),
        "kernel meta-domain `ExprKind` must be excluded from suggest_arms: {expr_kind_arms:#?}"
    );
    let zstructs = program["zstructs"].as_array().expect("zstruct list");
    assert!(
        zstructs.iter().any(|zstruct| {
            zstruct["name"].as_str().is_some_and(|name| name.ends_with("Config"))
                && zstruct["has_dyn_trait"] == Value::Bool(true)
        }),
        "stateful zstruct missing or lacks AsDynTrait in {program:#?}"
    );
    let decl_zfns = program["decl_zfns"].as_array().expect("decl zfn list");
    assert!(
        decl_zfns
            .iter()
            .any(|decl| decl["name"].as_str().is_some_and(|name| name.ends_with("Step"))),
        "decl zfn missing from {program:#?}"
    );
    let zfns = program["zfns"].as_array().expect("zfn list");
    assert!(
        zfns.iter().any(|zfn| {
            zfn["name"].as_str().is_some_and(|name| name.ends_with("Double"))
                && zfn["kind"] == "zfn"
        }),
        "local zfn missing from {program:#?}"
    );
    assert!(
        zfns.iter().any(|zfn| {
            zfn["name"].as_str().is_some_and(|name| name.ends_with("StepImpl"))
                && zfn["kind"] == "zfn"
                && zfn["sig_name"]
                    .as_str()
                    .is_some_and(|sig| sig.ends_with("Step"))
                && zfn["attached_sigs"]
                    .as_array()
                    .is_some_and(|sigs| sigs.iter().any(|s| s.as_str().is_some_and(|v| v.ends_with("Step"))))
        }),
        "StepImpl missing or missing attached Step signature in {program:#?}"
    );

    let clean = call_json(&client, "check_crate", json!({})).await;
    assert_eq!(clean["ok"], Value::Bool(true), "clean check failed: {clean:#?}");
    assert_eq!(clean["diagnostics"], json!([]));

    fixture.write_source(BROKEN_SOURCE);
    let broken = call_json(&client, "check_crate", json!({})).await;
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
    let restored = call_json(&client, "check_crate", json!({})).await;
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
            "expr": "TNat::Add::Call<TNat::lit!(2), TNat::lit!(3)>",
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
            "lhs": "TNat::Add::Call<TNat::lit!(2), TNat::lit!(3)>",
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
    assert_eq!(
        unequal["equal"],
        Value::Bool(false),
        "2 should not equal 3: {unequal:#?}"
    );
    assert!(
        unequal["lhs_normalized"]
            .as_str()
            .is_some_and(|text| text.contains("TNat::lit!(2)")),
        "expected normalized lhs in {unequal:#?}"
    );
    assert!(
        unequal["rhs_normalized"]
            .as_str()
            .is_some_and(|text| text.contains("TNat::lit!(3)")),
        "expected normalized rhs in {unequal:#?}"
    );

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
    assert!(
        arms["indices"]
            .as_array()
            .is_some_and(|indices| indices.iter().any(|index| index == "N")),
        "missing `N` index in {arms:#?}"
    );
    assert!(
        arms["snippet"]
            .as_str()
            .is_some_and(|snippet| snippet.contains("N = ...")),
        "missing ATB `N = ...` hint in {arms:#?}"
    );

    let double_line = CLEAN_SOURCE
        .lines()
        .position(|line| line.contains("Double::Call<K>"))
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
            .is_some_and(|bound| bound.contains("TNat::AsTrait")),
        "expected the Nat return bound in {goal:#?}"
    );
    assert!(
        goal["ambient_bindings"]
            .as_array()
            .is_some_and(|bindings| bindings.iter().any(|binding| binding["name"] == "N")),
        "expected ambient binding `N` in {goal:#?}"
    );

    client.cancel().await.expect("cancel client");
    server_task.await.expect("join server task").expect("server ok");
}

/// Spawn the real `cargo-du-t3` binary and drive it over stdio with the
/// official `rmcp` child-process transport.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn mcp_stdio_child_process_e2e() {
    let fixture = McpFixture::new("mcp-stdio");

    let mut command = tokio::process::Command::new(env!("CARGO_BIN_EXE_cargo-du-t3"));
    command
        .args(["du-t3", "mcp", "--project-dir"])
        .arg(fixture.project_dir())
        .env("CARGO_TARGET_DIR", fixture.target_dir())
        .env_remove("RUSTC_WORKSPACE_WRAPPER")
        .env_remove("DU_T3_DRIVER")
        .env_remove("DU_T3_DRIVER_IMPL")
        .env_remove("DU_T3_DRIVER_FORCE");

    let transport = TokioChildProcess::new(command).expect("spawn cargo-du-t3");
    let client = ().serve(transport).await.expect("connect child client");

    let tools = client.list_tools(None).await.expect("list tools");
    let names: Vec<String> = tools
        .tools
        .iter()
        .map(|tool| tool.name.to_string())
        .collect();
    for expected in TOOL_NAMES {
        assert!(
            names.iter().any(|name| name == expected),
            "child server is missing tool `{expected}` in {names:?}"
        );
    }

    let program = call_json(&client, "list_program", json!({})).await;
    assert!(
        program["zfns"]
            .as_array()
            .is_some_and(|zfns| zfns.iter().any(|zfn| {
                zfn["name"].as_str().is_some_and(|name| name.ends_with("Double"))
            })),
        "child server did not list Double: {program:#?}"
    );

    let checked = call_json(&client, "check_crate", json!({})).await;
    assert_eq!(
        checked["ok"],
        Value::Bool(true),
        "child server clean check failed: {checked:#?}"
    );

    let normalized = call_json(
        &client,
        "eval",
        json!({
            "expr": "TNat::Add::Call<TNat::lit!(2), TNat::lit!(3)>",
            "imports": ["use du_t3::std::TNat;"],
        }),
    )
    .await;
    assert!(
        normalized["normalized"]
            .as_str()
            .is_some_and(|text| text.contains("TNat::lit!(5)")),
        "child normalize did not reduce to 5: {normalized:#?}"
    );

    client.cancel().await.expect("cancel child client");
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
                "expr": "TNat::Add::Call<TNat::lit!(2), TNat::lit!(3)>",
                "imports": imports,
            }),
        ),
        call_json(
            &client,
            "check_eq",
            json!({
                "lhs": "TNat::Add::Call<TNat::lit!(2), TNat::lit!(3)>",
                "rhs": "TNat::lit!(5)",
                "imports": imports,
            }),
        ),
        call_json(&client, "check_crate", json!({})),
    );

    assert_eq!(
        normalized["ok"],
        Value::Bool(true),
        "concurrent normalize failed: {normalized:#?}"
    );
    assert!(
        normalized["normalized"]
            .as_str()
            .is_some_and(|text| text.contains("TNat::lit!(5)")),
        "concurrent normalize did not reduce to 5: {normalized:#?}"
    );
    assert_eq!(
        equal["ok"],
        Value::Bool(true),
        "concurrent check_eq failed: {equal:#?}"
    );
    assert_eq!(
        equal["equal"],
        Value::Bool(true),
        "concurrent check_eq should prove 2 + 3 = 5: {equal:#?}"
    );
    assert_eq!(
        checked["ok"],
        Value::Bool(true),
        "concurrent check_crate failed: {checked:#?}"
    );

    client.cancel().await.expect("cancel client");
    server_task.await.expect("join server task").expect("server ok");
}

/// A syntactically valid but unresolvable type expression must come back as a
/// structured `ok: false` result carrying the captured compiler diagnostic,
/// never as a success with an `{errors}` placeholder.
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

    let normalized = call_json(
        &client,
        "eval",
        json!({ "expr": "NonExistentDomain::Foo" }),
    )
    .await;
    assert_eq!(
        normalized["ok"],
        Value::Bool(false),
        "unresolved type should not normalize successfully: {normalized:#?}"
    );
    assert!(
        normalized["normalized"].is_null(),
        "unresolved type must not report a normal form: {normalized:#?}"
    );
    assert!(
        normalized["error"]
            .as_str()
            .is_some_and(|error| !error.trim().is_empty()),
        "unresolved type must carry a compiler diagnostic: {normalized:#?}"
    );

    client.cancel().await.expect("cancel client");
    server_task.await.expect("join server task").expect("server ok");
}

/// Exact structured assertions for `ZfnSummary::holes`, `CrateSummary::holes`,
/// `WorkspaceService::holes`, and the MCP `du_t3_holes` + `list_program` tools
/// across direct, match-arm, block, struct-literal, nested-call, and cross-fn
/// reused `?name` holes.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn mcp_named_typed_holes_dictionary_exact() {
    use du_t3_driver::service::{GoalView, HoleContextEntry, HoleInfoView};

    const HOLES_SOURCE: &str = r#"
du_t3::setup!();
use du_t3::std::{TBool, TNat, TPair};

du_t3::program! {
    zfn Direct<N: TNat::AsTrait>: TNat::AsTrait {
        ?rhs
    }

    zfn OtherDirect<B: TBool::AsTrait>: TBool::AsTrait {
        ?rhs
    }

    zfn Step<A: TNat::AsTrait, B: TNat::AsTrait>: TNat::AsTrait {
        match A {
            TNat::Zero => ?base,
            TNat::Succ<P: TNat::AsTrait> => TNat::Add::Call<?lhs, B>,
        }
    }

    zfn PairHole<U: Unit::AsTrait>: TPair::AsTrait<TNat::AsType, TBool::AsType> {
        TPair::AsTrait<TNat::AsType, TBool::AsType> {
            type Fst = ?fst;
            type Snd = TBool::True;
        }
    }
}
"#;

    let fixture = McpFixture::new("mcp-holes");
    fixture.write_source(HOLES_SOURCE);
    let service = WorkspaceService::new(fixture.project_dir().to_path_buf());

    let summary = service.list_program(None).expect("list_program with holes");
    let direct_zfn = summary
        .zfns
        .iter()
        .find(|z| z.name == "Direct")
        .expect("Direct zfn summary");
    let direct_hole = direct_zfn.holes.get("rhs").expect("Direct::rhs hole");
    assert_eq!(direct_hole.name, "rhs");
    assert_eq!(direct_hole.owner, "Direct");
    assert_eq!(
        direct_hole.goal,
        GoalView {
            direct: vec!["du_t3::du_t3_std::TNat::AsTrait".into()],
            indirect: vec![],
        }
    );
    assert_eq!(direct_hole.suggestions.in_scope, vec!["N"]);
    assert_eq!(
        direct_hole.context,
        vec![HoleContextEntry {
            name: "N".into(),
            bounds: vec!["du_t3::du_t3_std::TNat::AsTrait".into()],
        }]
    );

    let crate_keys: Vec<String> = summary.holes.keys().cloned().collect();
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
        summary.holes["OtherDirect::rhs"].goal,
        GoalView {
            direct: vec!["du_t3::du_t3_std::TBool::AsTrait".into()],
            indirect: vec![],
        }
    );
    assert_eq!(
        summary.holes["PairHole::fst"].goal,
        GoalView {
            direct: vec!["du_t3::TypeCheck<du_t3::du_t3_std::TNat::AsType>".into()],
            indirect: vec![],
        }
    );
    assert_eq!(
        summary.holes["Step::lhs"].goal,
        GoalView {
            direct: vec!["du_t3::du_t3_std::TNat::AsTrait".into()],
            indirect: vec!["(): du_t3::du_t3_std::TNat::Add::CanCall<?lhs, B>".into()],
        }
    );
    assert_eq!(
        summary.holes["Step::lhs"].context,
        vec![
            HoleContextEntry {
                name: "B".into(),
                bounds: vec!["du_t3::du_t3_std::TNat::AsTrait".into()],
            },
            HoleContextEntry {
                name: "P".into(),
                bounds: vec!["du_t3::du_t3_std::TNat::AsTrait".into()],
            },
        ]
    );
    assert_eq!(summary.holes["Step::lhs"].suggestions.in_scope, vec!["B", "P"]);

    let server = new_server(service);
    let (server_transport, client_transport) = tokio::io::duplex(8 * 1024 * 1024);
    let server_task = tokio::spawn(async move {
        let running = server.serve(server_transport).await?;
        running.waiting().await?;
        Ok::<(), Box<dyn std::error::Error + Send + Sync>>(())
    });
    let client = ().serve(client_transport).await.expect("connect client");

    let mcp_holes_val = call_json(&client, "du_t3_holes", json!({})).await;
    let mcp_holes: std::collections::BTreeMap<String, HoleInfoView> =
        serde_json::from_value(mcp_holes_val).expect("deserialize du_t3_holes");
    assert_eq!(mcp_holes, summary.holes);

    let def = call_json(&client, "show_definition", json!({ "name": "Step" })).await;
    assert_eq!(def["kind"], "zfn");
    assert!(
        def["source"]
            .as_str()
            .is_some_and(|s| s.contains("zfn Step<A: TNat::AsTrait, B: TNat::AsTrait>")),
        "unexpected show_definition output: {def:#?}"
    );

    let filled = call_json(
        &client,
        "fill_hole",
        json!({ "hole": "Step::lhs", "expr": "P", "apply": false }),
    )
    .await;
    assert_eq!(filled["typechecks"], Value::Bool(true));
    assert_eq!(filled["applied"], Value::Bool(false));
    assert!(
        !filled["remaining_holes"]
            .as_object()
            .expect("remaining_holes")
            .contains_key("Step::lhs"),
        "Step::lhs should be resolved in remaining_holes: {filled:#?}"
    );

    client.cancel().await.expect("cancel client");
    server_task.await.expect("join server task").expect("server ok");
}

/// Regression test for `WorkspaceService` cache isolation and path-dep
/// invalidation:
///
/// 1. Polluting the project's shared `target/debug/deps` with an external
///    `RUSTFLAGS="-Znext-solver"` build must not corrupt or stale-cache
///    `WorkspaceService` (which isolates artifacts in `target/du-t3-service`).
/// 2. Editing a local path dependency's source must automatically invalidate
///    the cached context so the updated upstream definition is visible without
///    touching `Cargo.toml`.
#[test]
fn workspace_service_survives_next_solver_pollution_and_path_dep_edits() {
    let root = unique_temp_dir("mcp-cache-isolation");
    let dep_dir = root.join("up_dep");
    let app_dir = root.join("app");
    fs::create_dir_all(dep_dir.join("src")).expect("create up_dep src");
    fs::create_dir_all(app_dir.join("src")).expect("create app src");

    let du_t3_dir = workspace_root().join("crates/du-t3");
    fs::write(
        root.join("Cargo.toml"),
        "[workspace]\nresolver = \"3\"\nmembers = [\"up_dep\", \"app\"]\n",
    )
    .expect("write workspace Cargo.toml");
    fs::write(
        dep_dir.join("Cargo.toml"),
        format!(
            "[package]\nname = \"up_dep\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n\
             [dependencies]\ndu-t3 = {{ path = \"{}\" }}\n",
            du_t3_dir.display()
        ),
    )
    .expect("write up_dep Cargo.toml");
    fs::write(
        app_dir.join("Cargo.toml"),
        format!(
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n\
             [dependencies]\ndu-t3 = {{ path = \"{}\" }}\nup_dep = {{ path = \"../up_dep\" }}\n",
            du_t3_dir.display()
        ),
    )
    .expect("write app Cargo.toml");

    fs::write(
        dep_dir.join("src/lib.rs"),
        "du_t3::setup!();\ndu_t3::program! { zenum Flag { Off, On } }\n",
    )
    .expect("write up_dep lib.rs");
    fs::write(
        app_dir.join("src/lib.rs"),
        "du_t3::setup!();\nuse up_dep::Flag;\n\
         du_t3::program! {\n\
             zfn Flip<F: Flag::AsTrait>: Flag::AsTrait {\n\
                 use Flag::intro::*;\n\
                 match F { Off => On, On => Off }\n\
             }\n\
         }\n",
    )
    .expect("write app lib.rs");

    let lock = workspace_root().join("Cargo.lock");
    if lock.is_file() {
        fs::copy(&lock, root.join("Cargo.lock")).expect("copy Cargo.lock");
    }
    let toolchain = workspace_root().join("rust-toolchain.toml");
    if toolchain.is_file() {
        fs::copy(&toolchain, root.join("rust-toolchain.toml")).expect("copy rust-toolchain.toml");
    }

    let service = WorkspaceService::new(root.clone());
    let first = service
        .check_crate(Some("app"))
        .expect("initial check_crate succeeds");
    assert!(first.ok, "expected clean check: {first:#?}");

    let polluter = std::process::Command::new(
        std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string()),
    )
        .args(["check", "-p", "app", "--offline"])
        .current_dir(&root)
        .env("RUSTC_BOOTSTRAP", "1")
        .env("RUSTFLAGS", "-Znext-solver")
        .output()
        .expect("run -Znext-solver cargo check");
    assert!(
        polluter.status.success(),
        "polluting check failed:\n{}",
        String::from_utf8_lossy(&polluter.stderr)
    );

    let after_pollution = service
        .check_crate(Some("app"))
        .expect("check_crate after -Znext-solver pollution succeeds");
    assert!(
        after_pollution.ok,
        "WorkspaceService became stale after -Znext-solver build: {after_pollution:#?}"
    );

    std::thread::sleep(std::time::Duration::from_millis(20));
    fs::write(
        dep_dir.join("src/lib.rs"),
        "du_t3::setup!();\ndu_t3::program! { zenum Flag { Off, On, Pending } }\n",
    )
    .expect("update up_dep lib.rs with new Pending constructor");

    let after_dep_edit = service
        .check_crate(Some("app"))
        .expect("check_crate after path dep edit runs");
    assert!(
        !after_dep_edit.ok
            && after_dep_edit
                .diagnostics
                .iter()
                .any(|d| d.message.contains("Pending")),
        "expected missing arm diagnostic for new `Pending` ctor after editing path dep: {after_dep_edit:#?}"
    );

    let _ = fs::remove_dir_all(&root);
}
