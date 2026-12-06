//! Build script for `du-t3-driver`: records the exact `rustc -vV` version string
//! for runtime toolchain-mismatch checks and wires the sysroot library rpath
//! when the `driver` feature is enabled.

use std::process::Command;

fn main() {
    println!("cargo:rerun-if-env-changed=RUSTC");
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string());

    if let Ok(out) = Command::new(&rustc).arg("-vV").output() {
        if out.status.success() {
            let ver = String::from_utf8_lossy(&out.stdout);
            let single_line = ver.lines().collect::<Vec<_>>().join(" | ");
            println!("cargo:rustc-env=DU_T3_RUSTC_VERSION={single_line}");
        }
    }

    if std::env::var_os("CARGO_FEATURE_DRIVER").is_some() {
        if let Ok(out) = Command::new(&rustc).args(["--print", "sysroot"]).output() {
            if out.status.success() {
                let sysroot = String::from_utf8_lossy(&out.stdout).trim().to_string();
                let lib_dir = format!("{sysroot}/lib");
                println!("cargo:rustc-link-search=native={lib_dir}");
                println!("cargo:rustc-link-arg-bin=du-t3-driver-impl=-Wl,-rpath,{lib_dir}");
                println!("cargo:rustc-link-arg-bin=cargo-du-t3=-Wl,-rpath,{lib_dir}");
                println!("cargo:rustc-link-arg-tests=-Wl,-rpath,{lib_dir}");
                if let Ok(target) = std::env::var("TARGET") {
                    let target_lib_dir = format!("{sysroot}/lib/rustlib/{target}/lib");
                    println!("cargo:rustc-link-search=native={target_lib_dir}");
                    println!(
                        "cargo:rustc-link-arg-bin=du-t3-driver-impl=-Wl,-rpath,{target_lib_dir}"
                    );
                    println!(
                        "cargo:rustc-link-arg-bin=cargo-du-t3=-Wl,-rpath,{target_lib_dir}"
                    );
                    println!("cargo:rustc-link-arg-tests=-Wl,-rpath,{target_lib_dir}");
                }
            }
        }
    }
}
