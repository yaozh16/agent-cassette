//! Real inference tests use the configured provider, or an explicit E2E provider.
use agent_cassette::{config::AppConfig, proxy::provider::ProviderConfig};
use std::{env, fs};

pub fn live_provider() -> ProviderConfig {
    let names = [
        "AGENT_CASSETTE_E2E_PROVIDER",
        "AGENT_CASSETTE_E2E_API_BASE",
        "AGENT_CASSETTE_E2E_MODEL",
        "AGENT_CASSETTE_E2E_API_KEY_ENV",
    ];
    if names.iter().any(|name| env::var_os(name).is_some()) {
        let [provider, api_base, model, api_key_env] = names.map(|name| {
            env::var(name).unwrap_or_else(|_| panic!("set {name} for the E2E provider override"))
        });
        return ProviderConfig {
            provider,
            api_base,
            model,
            api_key_env,
        };
    }
    let raw = fs::read_to_string("config.toml")
        .expect("real Provider tests require config.toml or the four AGENT_CASSETTE_E2E_* provider settings");
    AppConfig::from_toml_str(&raw)
        .expect("invalid config.toml")
        .proxy
        .provider
}
