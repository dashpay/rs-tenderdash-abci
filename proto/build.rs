use std::env;

use tenderdash_proto_compiler::{GenerationMode, resolve_output_base};

/// Generate Tenderdash protobuf bindings for the enabled client/server features
/// and always generate the no-std bindings.
///
/// Defaults `TENDERDASH_COMMITISH` to `DEFAULT_VERSION` when unset, empty, or
/// not valid Unicode. Uses `TENDERDASH_PROTO_OUT_DIR`, falling back to Cargo's
/// `OUT_DIR`, for generated files. Exits with status 1 if the output directory
/// cannot be resolved or protobuf generation returns an error.
fn main() {
    // Pinned to the head of the Tenderdash stack ending in dashpay/tenderdash#1758
    // (not yet merged).
    // TODO: re-pin to a Tenderdash release once cut and remove this comment.
    const DEFAULT_VERSION: &str = "01f7531da34057ab7e2e0e86da7d952261a3d8eb";

    // check if TENDERDASH_COMMITISH is already set; if not, set it to the current
    // version
    let commitish = env::var("TENDERDASH_COMMITISH").unwrap_or_default();
    if commitish.is_empty() {
        unsafe {
            env::set_var("TENDERDASH_COMMITISH", DEFAULT_VERSION);
        }
    }

    // build gRPC server and client
    // note it should be safe to build both server and client; we will just not use
    // them in the lib.rs

    let output_base = resolve_output_base().unwrap_or_else(|e| {
        eprintln!("[error] => resolve output base failed: {e}");
        std::process::exit(1);
    });
    println!(
        "[info] => Using Tenderdash proto output dir: {}",
        output_base.display()
    );
    println!(
        "cargo:rustc-env=TENDERDASH_PROTO_OUT_DIR={}",
        output_base.display()
    );

    #[cfg(feature = "server")]
    // build gRPC server (includes client)
    run_proto_compile(GenerationMode::GrpcServer);
    #[cfg(feature = "client")]
    // build gRPC client only
    run_proto_compile(GenerationMode::GrpcClient);
    // we always build nostd version
    run_proto_compile(GenerationMode::NoStd);

    println!("cargo:rerun-if-changed=../proto-compiler/src");
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-env-changed=CARGO_PKG_VERSION");
    println!("cargo:rerun-if-env-changed=TENDERDASH_COMMITISH");
    println!("cargo:rerun-if-env-changed=TENDERDASH_PROTO_OUT_DIR");
    println!("cargo:rerun-if-env-changed=TENDERDASH_DIR");
}

fn run_proto_compile(mode: GenerationMode) {
    if let Err(e) = tenderdash_proto_compiler::proto_compile(mode) {
        eprintln!("[error] => proto compile failed: {e}");
        std::process::exit(1);
    }
}
