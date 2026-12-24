//! Assemble local and live upstreams for gateway tests.
use super::config::TestConfig;
use agent_cassette::common::operation_directory::{
    create_operation_directory, OperationDirectoryConfig,
};
use agent_cassette::upstream::{
    create_upstream_service, CredentialInput, UpstreamInput, UpstreamKind, UpstreamService,
};
use std::sync::Arc;
pub async fn create_test_upstreams(
    work: &std::path::Path,
    cfg: &mut TestConfig,
    provider: Option<agent_cassette::proxy::provider::ProviderConfig>,
) -> Arc<dyn UpstreamService> {
    if let Some(provider) = provider {
        cfg.proxy.provider = provider;
    } else {
        write_test_upstream_catalog(work, cfg);
    }
    let directory = create_operation_directory(&OperationDirectoryConfig {
        root: work.to_path_buf(),
    })
    .unwrap();
    create_upstream_service(Some(test_upstream_input(cfg)), &directory)
        .await
        .unwrap()
}

fn test_upstream_input(cfg: &TestConfig) -> UpstreamInput {
    let kind = if cfg
        .proxy
        .provider
        .provider
        .eq_ignore_ascii_case("anthropic")
    {
        UpstreamKind::Anthropic
    } else {
        UpstreamKind::OpenaiCompatible
    };
    UpstreamInput {
        id: "default".to_string(),
        name: Some(cfg.proxy.provider.provider.clone()),
        kind,
        base_url: cfg.proxy.provider.api_base.clone(),
        default_model: cfg.proxy.provider.model.clone(),
        credential: Some(CredentialInput::Environment {
            name: cfg.proxy.provider.api_key_env.clone(),
        }),
        enabled: true,
        make_default: true,
    }
}

/// 写入生产格式的持久 Upstream catalog，供不验证 Provider 网络链路的流程测试使用。
/// 测试仍走真实存储恢复、真实进程和真实端口，不替换任何运行时组件。
pub fn write_test_upstream_catalog(work: &std::path::Path, cfg: &TestConfig) {
    let input = test_upstream_input(cfg);
    let kind = input.kind;
    let catalog_path = work.join("data/upstreams.json");
    std::fs::create_dir_all(catalog_path.parent().unwrap()).unwrap();
    std::fs::write(
        &catalog_path,
        serde_json::to_vec_pretty(&serde_json::json!({
            "entries": [{
                "input": {
                    "id": input.id,
                    "name": input.name,
                    "kind": kind,
                    "base_url": input.base_url,
                    "default_model": input.default_model,
                    "credential": null,
                    "enabled": true,
                    "make_default": true
                },
                "credential": {
                    "source": "managed",
                    "value": uuid::Uuid::new_v4().to_string()
                },
                "models": [cfg.proxy.provider.model],
                "is_default": true
            }]
        }))
        .unwrap(),
    )
    .unwrap();
}
