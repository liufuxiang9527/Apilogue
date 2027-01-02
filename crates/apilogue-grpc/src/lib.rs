//! PRO-06 / PRO-10 gRPC client crate.
//!
//! - `proto`: proto2 / proto3 parser, import resolution, built-in well-known
//!   and `google.rpc` descriptors, reflection descriptor conversion.
//! - `codec`: dynamic protobuf wire <-> JSON conversion.
//! - `client`: h2-based gRPC client with TLS / mTLS / custom CA, deadlines,
//!   metadata (including `-bin`), unary + three streaming modes and server
//!   reflection / status detail decoding.

pub mod client;
pub mod codec;
pub mod proto;

pub use client::{
    GrpcCallConfig, GrpcCommand, GrpcCompression, GrpcEndpoint, GrpcEvent, GrpcStatus,
    reflection_fetch_schema, reflection_file_containing_symbol, reflection_list_services,
    start_call, status_code_name,
};
pub use codec::{
    decode_message, decode_response, encode_message, encode_request, example_json,
};
pub use proto::{
    FieldDescriptor, FieldKind, FieldLabel, GrpcCallKind, GrpcMethodInfo, GrpcSchema,
    MessageDescriptor, MethodDescriptor, builtin_schema, load_proto_schema,
    parse_proto_text, parsed_file_from_descriptor, schema_from_file_descriptors,
    schema_from_proto_text,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GrpcError {
    message: String,
}

impl GrpcError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl std::fmt::Display for GrpcError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for GrpcError {}
