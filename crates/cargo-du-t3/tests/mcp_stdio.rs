//! Layer 4 black-box MCP child-process test: spawns the real `cargo-du-t3 mcp`
//! binary and drives it over stdio via `rmcp`'s `TokioChildProcess` transport.

#![cfg(feature = "driver")]
#![cfg_attr(feature = "driver", feature(rustc_private))]

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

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
    impl zfn Step {} <N> for StepAdapter = StepImpl<N>;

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

    /// The dedicated Cargo target directory.
    fn target_dir(&self) -> PathBuf {
        self.root.join("target")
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
        program["items"]
            .as_array()
            .is_some_and(|items| items.iter().any(|item| {
                item["name"].as_str().is_some_and(|name| name.ends_with("Double"))
            })),
        "child server did not list Double: {program:#?}"
    );

    let checked = call_json(&client, "check", json!({})).await;
    assert_eq!(
        checked["ok"],
        Value::Bool(true),
        "child server clean check failed: {checked:#?}"
    );

    let full = call_json(
        &client,
        "cargo_verify",
        json!({ "mode": "check", "timeout_secs": 600 }),
    )
    .await;
    assert_eq!(
        full["ok"],
        Value::Bool(true),
        "child server cargo_verify failed: {full:#?}"
    );
    assert_eq!(
        full["exit_code"],
        json!(0),
        "child cargo check must exit 0: {full:#?}"
    );

    let normalized = call_json(
        &client,
        "eval",
        json!({
            "expr": "TNat::Add<TNat::lit!(2), TNat::lit!(3)>",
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
