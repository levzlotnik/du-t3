//! Build script for `du-t3-lsp`: wires the sysroot library rpath for tests
//! linking `librustc_driver` when the `driver` feature is enabled.

use std::process::Command;

fn main() {
    println!("cargo:rerun-if-env-changed=RUSTC");
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string());

    if std::env::var_os("CARGO_FEATURE_DRIVER").is_some() {
        if let Ok(out) = Command::new(&rustc).args(["--print", "sysroot"]).output() {
            if out.status.success() {
                let sysroot = String::from_utf8_lossy(&out.stdout).trim().to_string();
                let lib_dir = format!("{sysroot}/lib");
                println!("cargo:rustc-link-search=native={lib_dir}");
                println!("cargo:rustc-link-arg-tests=-Wl,-rpath,{lib_dir}");
                if let Ok(target) = std::env::var("TARGET") {
                    let target_lib_dir = format!("{sysroot}/lib/rustlib/{target}/lib");
                    println!("cargo:rustc-link-search=native={target_lib_dir}");
                    println!("cargo:rustc-link-arg-tests=-Wl,-rpath,{target_lib_dir}");
                }
            }
        }
    }
}
