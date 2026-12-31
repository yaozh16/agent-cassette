use crate::common::contracts::protocol::LlmRequest;
use crate::common::helpers::error::Result;

pub fn parse_request(body: &serde_json::Value) -> Result<LlmRequest> {
    Ok(serde_json::from_value(body.clone())?)
}
