use std::collections::HashMap;

use crate::common::config::Config;
use crate::common::helpers::error::{Error, Result};
use crate::common::operation_directory::OperationDirectoryConfig;
use crate::config::AppConfig;
use crate::control::config::ControlConfig;
use crate::control::group::ServiceGroupConfig;
use crate::gateway::GatewayConfig;
use crate::proxy::ProxyConfig;
use crate::recorder::RecorderConfig;
use crate::replay::ReplayConfig;
use crate::script_store::ScriptStoreConfig;
use crate::telemetry::TelemetryConfig;

pub(crate) fn load(raw: &str) -> Result<AppConfig> {
    let value = parse_toml(raw)?;
    let mut sections = serde_json::to_value(value)?;
    let actual = sections.to_string();
    let sections = sections.as_object_mut().ok_or_else(|| {
        Error::configuration(
            "<root>",
            "a TOML document containing configuration sections",
            "[gateway]",
            actual,
        )
    })?;
    let operation_directory =
        take_optional_config::<OperationDirectoryConfig>(sections, "operation_directory")?;
    let gateway = take_config::<GatewayConfig>(sections, "gateway")?;
    let proxy = take_config::<ProxyConfig>(sections, "proxy")?;
    let recorder = take_config::<RecorderConfig>(sections, "recorder")?;
    let replay = take_config::<ReplayConfig>(sections, "replay")?;
    let script_store = take_config::<ScriptStoreConfig>(sections, "script_store")?;
    let control = take_config::<ControlConfig>(sections, "control")?;
    let telemetry = take_config::<TelemetryConfig>(sections, "telemetry")?;
    let tool = take_optional_config(sections, "tool")?;
    let mcp = take_optional_config::<crate::mcp::McpConfig>(sections, "mcp")?;
    let vcr = take_optional_config::<crate::vcr::VcrConfig>(sections, "vcr")?;
    let service_groups = take_service_groups(sections)?;
    if let Some((name, actual)) = sections.iter().next() {
        return Err(Error::configuration(
            name,
            "a registered top-level configuration section",
            "operation_directory, gateway, proxy, recorder, replay, script_store, control, telemetry, tool, mcp, vcr, or service_groups",
            actual.to_string(),
        ));
    }
    Ok(AppConfig {
        operation_directory,
        gateway,
        proxy,
        recorder,
        replay,
        script_store,
        control,
        telemetry,
        tool,
        mcp,
        vcr,
        service_groups,
    })
}

fn take_optional_config<T: Config + Default>(
    sections: &mut serde_json::Map<String, serde_json::Value>,
    name: &str,
) -> Result<T> {
    match sections.remove(name) {
        Some(value) => T::from_json(value).map_err(|error| error.within_configuration(name)),
        None => Ok(T::default()),
    }
}

fn parse_toml(raw: &str) -> Result<toml::Value> {
    toml::from_str(raw).map_err(|error: toml::de::Error| {
        let actual = error
            .span()
            .and_then(|span| raw.get(span))
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or("<unavailable>");
        Error::configuration("<toml>", "valid TOML syntax", "key = \"value\"", actual)
    })
}

fn take_config<T: Config>(
    sections: &mut serde_json::Map<String, serde_json::Value>,
    name: &str,
) -> Result<T> {
    let value = sections.remove(name).unwrap_or(serde_json::Value::Null);
    T::from_json(value).map_err(|error| error.within_configuration(name))
}

fn take_service_groups(
    sections: &mut serde_json::Map<String, serde_json::Value>,
) -> Result<HashMap<String, ServiceGroupConfig>> {
    let Some(value) = sections.remove("service_groups") else {
        return Ok(HashMap::new());
    };
    let groups = value.as_object().ok_or_else(|| {
        Error::configuration(
            "service_groups",
            "a table of named service-group configurations",
            "[service_groups.example]",
            value.to_string(),
        )
    })?;
    groups
        .iter()
        .map(|(id, value)| {
            crate::common::helpers::validate_id(id)?;
            if id == "default" {
                return Err(Error::configuration(
                    "service_groups.default",
                    "a non-reserved service-group id",
                    "[service_groups.example]",
                    "default",
                ));
            }
            ServiceGroupConfig::from_json(value.clone())
                .map(|config| (id.clone(), config))
                .map_err(|error| error.within_configuration(&format!("service_groups.{id}")))
        })
        .collect()
}
