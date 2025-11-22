//! Build script: compiles `proto/atlas/v1/*.proto` to Rust types via
//! `tonic_build`. Output is written to `$OUT_DIR/atlas.v1.rs` (named after
//! the proto package) and consumed by `lib.rs` via `include!`.

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let protos = &[
        "../../proto/atlas/v1/types.proto",
        "../../proto/atlas/v1/control_plane.proto",
    ];

    // Root for `import "atlas/v1/types.proto"` lookups.
    let includes = &["../../proto"];

    // Re-run build.rs when any of these inputs change.
    for p in protos {
        println!("cargo:rerun-if-changed={p}");
    }
    for inc in includes {
        println!("cargo:rerun-if-changed={inc}");
    }

    tonic_build::configure()
        .build_server(true)
        .build_client(true)
        // type_attribute / message_attribute can add `#[derive(...)]` to the
        // generated types (e.g. Serialize). Left off to avoid conflicts
        // between prost's enum representation and serde tags.
        .compile_protos(protos, includes)?;

    Ok(())
}
