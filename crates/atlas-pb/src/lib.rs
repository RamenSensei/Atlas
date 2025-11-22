#![allow(clippy::pedantic)]
#![allow(clippy::all)]

//! `atlas-pb` — protobuf-generated types and Rust-side conversions.
//!
//! Compiles `proto/atlas/v1/*.proto` via `tonic_build` in `build.rs` and
//! provides hand-written `From`/`TryFrom` impls between the generated
//! types and the internal strongly-typed values (`Order`, `Price`, ...).
//!
//! ## Usage
//!
//! ```ignore
//! use atlas_pb::v1::ControlPlaneClient;
//! use atlas_pb::v1::PlaceOrderRequest;
//!
//! let mut client = ControlPlaneClient::connect("http://[::1]:50051").await?;
//! let resp = client.place_order(PlaceOrderRequest { ... }).await?;
//! ```

/// Generated `atlas.v1` namespace.
pub mod v1 {
    // tonic_build emits files named "<package>.rs"; our package is
    // "atlas.v1", so the generated file is "atlas.v1.rs".
    include!(concat!(env!("OUT_DIR"), "/atlas.v1.rs"));
}

/// Conversions between internal Rust types and proto types.
pub mod conversions;

/// Conversion error type.
pub mod error;

pub use error::ConvertError;
