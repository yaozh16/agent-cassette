//! Shared fixtures and assembly for container-level end-to-end tests.
mod config;
mod fixtures;
mod gateway;
mod provider;
mod stream;
mod upstream;

pub(crate) use config::{base_toml, free_port, parse_config, temp_dir};
pub(crate) use fixtures::{chat_body_for_model, group_chat_body, sample_script, sample_trajectory};
pub(crate) use gateway::{
    start_gateway, start_gateway_with_actrail, start_gateway_with_mcp, start_gateway_with_provider,
    start_gateway_with_vcr, wait_ready, ForwardBackend,
};
pub(crate) use provider::live_provider;
pub(crate) use stream::{chunk_contents, first_content_chunk_ms, measure_chunk_offsets};
pub(crate) use upstream::{create_test_upstreams, write_test_upstream_catalog};
