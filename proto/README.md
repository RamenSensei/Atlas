# Atlas-MARS gRPC / Protobuf Contract

The wire contract between the Rust market kernel, the Go control plane, and
the Python research stack. All cross-process and cross-language calls must be
defined here before being implemented anywhere else.

## Layout

```
proto/
├── buf.yaml            # buf project config + lint rules
├── buf.gen.yaml        # Multi-language codegen config
└── atlas/v1/
    ├── types.proto         # Shared domain types (Price/Qty/Side/Order/Fill)
    └── control_plane.proto # ControlPlane gRPC service
```

## Design rules

1. **Version lives in the package name.** `atlas.v1` is frozen for
   backward-compatible changes only; breaking changes go to `atlas.v2`.
2. **Every enum reserves `_UNSPECIFIED = 0`.** proto3's default value must
   carry a meaningful "absent" semantic.
3. **Price and Qty travel as strings.** JSON and JavaScript cannot represent
   `int64` safely; strings are unambiguous and audit-friendly.
4. **Streams power realtime push.** For example, `SubscribeBook` returns
   `stream BookSnapshot`.
5. **Errors use gRPC `Status`.** Do not encode business errors as fields in
   the response message.

## Generating bindings

### Rust (`prost` + `tonic` via `build.rs`)

Each Rust crate that needs the schema invokes `tonic_build::compile_protos`
from its own `build.rs`. No external `buf` tool is required — `cargo build`
on its own is enough.

### Go (`buf generate` or manual `protoc`)

```bash
cd proto
buf generate
# → services/control-plane/internal/pb/atlas/v1/*.pb.go
```

### Python (`buf generate`)

```bash
cd proto
buf generate
# → ai/atlas_pb/v1/*.py
```

## Lint and compatibility checks

```bash
buf lint
buf breaking --against '.git#branch=main'
```
