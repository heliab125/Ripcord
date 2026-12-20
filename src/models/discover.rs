//! Normalized model discovery for configured providers.
//!
//! Discovery is used by the desktop app and reuses the provider's credential
//! resolution. Credentials are sent only to the configured endpoint (redirects
//! are not followed) and error messages never include secrets or response bodies.
use std::{collections::BTreeSet, time::Duration};

use serde::{Deserialize, Serialize};
use url::Url;

use crate::config::{CredentialsStore, ProviderConfig};

use super::ModelError;

const DISCOVERY_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_MODELS: usize = 2_000;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelInfo {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owned_by: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AuthStyle {
    Bearer,
    Anthropic,
    Gemini,
}

impl AuthStyle {
    fn for_provider(kind: &str, adapter: &str) -> Self {
        if matches!(adapter, "gemini-http" | "gemini-live") || kind == "gemini" {
            Self::Gemini
        } else if adapter == "anthropic" || kind == "anthropic" {
            Self::Anthropic
        } else {
            Self::Bearer
        }
    }
}

/// Fetch model identifiers from a provider's model listing endpoint.
pub async fn discover_models(
    provider: &ProviderConfig,
    store: &dyn CredentialsStore,
) -> Result<Vec<ModelInfo>, ModelError> {
    let profile = provider.profile();
    let kind = provider.kind.trim();
    let adapter = profile.adapter.as_str();
    let endpoint = profile.endpoint_url().map_err(|_| {
        ModelError::Config("Endpoint ausente para descoberta de modelos".into())
    })?;
    let base = Url::parse(endpoint)
        .map_err(|_| ModelError::Config("Endpoint inválido para descoberta de modelos".into()))?;
    if !matches!(base.scheme(), "http" | "https") {
        return Err(ModelError::Config(
            "Descoberta de modelos requer um endpoint HTTP(S)".into(),
        ));
    }
    let local = is_local_url(&base);
    let credential = match store.resolve(provider) {
        Ok((credential, _)) => credential,
        Err(ModelError::MissingEnv { .. }) if local => None,
        Err(error) => return Err(error),
    };
    let key = credential.as_ref().map(|value| value.expose());
    let auth = AuthStyle::for_provider(kind, adapter);
    let candidates = discovery_urls(kind, adapter, &base);
    let client = reqwest::Client::builder()
        .timeout(DISCOVERY_TIMEOUT)
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!("ripcord/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|_| ModelError::Unavailable("Não foi possível iniciar o cliente HTTP".into()))?;

    let mut last_error = None;
    for (index, url) in candidates.iter().enumerate() {
        let mut request = client.get(url.clone()).header("Accept", "application/json");
        if let Some(key) = key {
            request = match auth {
                AuthStyle::Bearer => request.bearer_auth(key),
                AuthStyle::Anthropic => request
                    .header("x-api-key", key)
                    .header("anthropic-version", "2023-06-01"),
                AuthStyle::Gemini => request.header("x-goog-api-key", key),
            };
        } else if auth == AuthStyle::Anthropic {
            request = request.header("anthropic-version", "2023-06-01");
        }
        let response = match request.send().await {
            Ok(response) => response,
            Err(_) => {
                return Err(ModelError::Unavailable(
                    "Não foi possível conectar ao endpoint".into(),
                ));
            }
        };
        let status = response.status();
        if matches!(status.as_u16(), 401 | 403) {
            return Err(ModelError::Unavailable(format!(
                "Credenciais recusadas pelo endpoint (HTTP {})",
                status.as_u16()
            )));
        }
        if !status.is_success() {
            if matches!(status.as_u16(), 404 | 405) && index + 1 < candidates.len() {
                last_error = Some(ModelError::Unavailable(format!(
                    "Endpoint de modelos não encontrado (HTTP {})",
                    status.as_u16()
                )));
                continue;
            }
            return Err(ModelError::Unavailable(format!(
                "Falha ao listar modelos (HTTP {})",
                status.as_u16()
            )));
        }
        let body: serde_json::Value = response
            .json()
            .await
            .map_err(|_| ModelError::Protocol("Resposta de modelos inválida".into()))?;
        let models = parse_models(&body, kind, adapter);
        if models.is_empty() {
            return Err(ModelError::Unavailable(
                "O endpoint respondeu sem modelos".into(),
            ));
        }
        return Ok(models);
    }
    Err(last_error
        .unwrap_or_else(|| ModelError::Unavailable("Nenhum endpoint de modelos disponível".into())))
}

fn is_local_url(url: &Url) -> bool {
    match url.host() {
        Some(url::Host::Domain(host)) => host.eq_ignore_ascii_case("localhost"),
        Some(url::Host::Ipv4(ip)) => ip.is_loopback() || ip.is_private(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback() || (ip.segments()[0] & 0xfe00) == 0xfc00,
        None => false,
    }
}

fn discovery_urls(kind: &str, adapter: &str, base: &Url) -> Vec<Url> {
    let endpoint = base.as_str().trim_end_matches('/');
    let mut urls = Vec::new();
    let mut push = |url: &str| {
        if let Ok(parsed) = Url::parse(url)
            && !urls.contains(&parsed)
        {
            urls.push(parsed);
        }
    };
    let ollama = kind == "ollama" || adapter == "ollama";
    if ollama {
        push(&format!("{endpoint}/api/tags"));
        push(&format!("{endpoint}/v1/models"));
        if base.path().trim_matches('/').is_empty() {
            push(&format!("{endpoint}/models"));
        }
        return urls;
    }
    let gemini = matches!(adapter, "gemini-http" | "gemini-live") || kind == "gemini";
    if gemini {
        push(&format!("{endpoint}/v1beta/models"));
        return urls;
    }
    if base.path().trim_matches('/').is_empty() {
        push(&format!("{endpoint}/models"));
        push(&format!("{endpoint}/v1/models"));
    } else {
        push(&format!("{endpoint}/models"));
    }
    urls
}

fn parse_models(body: &serde_json::Value, kind: &str, adapter: &str) -> Vec<ModelInfo> {
    let mut models = Vec::new();
    let gemini = matches!(adapter, "gemini-http" | "gemini-live") || kind == "gemini";
    if let Some(data) = body.get("data").and_then(serde_json::Value::as_array) {
        for entry in data {
            let Some(id) = entry
                .get("id")
                .or_else(|| entry.get("name"))
                .and_then(serde_json::Value::as_str)
                .map(str::trim)
                .filter(|id| !id.is_empty())
            else {
                continue;
            };
            models.push(ModelInfo {
                id: id.to_owned(),
                display_name: entry
                    .get("display_name")
                    .or_else(|| entry.get("displayName"))
                    .or_else(|| entry.get("name"))
                    .and_then(serde_json::Value::as_str)
                    .map(str::trim)
                    .filter(|name| !name.is_empty() && *name != id)
                    .map(str::to_owned),
                owned_by: entry
                    .get("owned_by")
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_owned),
            });
        }
    } else if let Some(entries) = body.get("models").and_then(serde_json::Value::as_array) {
        for entry in entries {
            let raw = entry
                .get("name")
                .or_else(|| entry.get("model"))
                .or_else(|| entry.get("id"))
                .and_then(serde_json::Value::as_str)
                .map(str::trim)
                .filter(|id| !id.is_empty());
            let Some(raw) = raw else { continue };
            if gemini {
                if let Some(methods) = entry
                    .get("supportedGenerationMethods")
                    .and_then(serde_json::Value::as_array)
                    && !methods.iter().any(|method| {
                        matches!(
                            method.as_str(),
                            Some("generateContent" | "bidiGenerateContent")
                        )
                    })
                {
                    continue;
                }
                let id = raw.strip_prefix("models/").unwrap_or(raw);
                models.push(ModelInfo {
                    id: id.to_owned(),
                    display_name: entry
                        .get("displayName")
                        .and_then(serde_json::Value::as_str)
                        .map(str::trim)
                        .filter(|name| !name.is_empty() && *name != id)
                        .map(str::to_owned),
                    owned_by: entry
                        .get("publisher")
                        .and_then(serde_json::Value::as_str)
                        .map(str::to_owned),
                });
            } else {
                models.push(ModelInfo {
                    id: raw.to_owned(),
                    display_name: entry
                        .get("display_name")
                        .or_else(|| entry.get("displayName"))
                        .and_then(serde_json::Value::as_str)
                        .map(str::trim)
                        .filter(|name| !name.is_empty() && *name != raw)
                        .map(str::to_owned),
                    owned_by: entry
                        .get("details")
                        .and_then(|details| details.get("family"))
                        .or_else(|| entry.get("owned_by"))
                        .and_then(serde_json::Value::as_str)
                        .map(str::to_owned),
                });
            }
        }
    } else if let Some(entries) = body.as_array() {
        for entry in entries {
            let Some(id) = entry
                .as_str()
                .or_else(|| entry.get("id").and_then(serde_json::Value::as_str))
                .or_else(|| entry.get("name").and_then(serde_json::Value::as_str))
                .map(str::trim)
                .filter(|id| !id.is_empty())
            else {
                continue;
            };
            models.push(ModelInfo {
                id: id.to_owned(),
                display_name: None,
                owned_by: None,
            });
        }
    }
    let mut seen = BTreeSet::new();
    models.retain(|model| seen.insert(model.id.clone()));
    models.sort_by(|left, right| left.id.cmp(&right.id));
    models.truncate(MAX_MODELS);
    models
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{SecretSource, SecretValue};

    struct FixedStore(Option<&'static str>);

    impl CredentialsStore for FixedStore {
        fn resolve(
            &self,
            _provider: &ProviderConfig,
        ) -> Result<(Option<SecretValue>, SecretSource), ModelError> {
            Ok((
                self.0.map(SecretValue::new),
                if self.0.is_some() {
                    SecretSource::CredentialsFile
                } else {
                    SecretSource::Keyless
                },
            ))
        }
        fn store(&self, _name: &str, _value: &SecretValue) -> Result<(), ModelError> {
            Ok(())
        }
        fn remove(&self, _name: &str) -> Result<(), ModelError> {
            Ok(())
        }
    }

    fn provider(kind: &str, endpoint: Option<&str>) -> ProviderConfig {
        ProviderConfig {
            kind: kind.into(),
            endpoint: endpoint.map(str::to_owned),
            model: Some("test-model".into()),
            ..Default::default()
        }
    }

    #[test]
    fn parses_openai_ollama_and_gemini_shapes() {
        let openai = serde_json::json!({
            "data": [
                {"id": "gpt-b", "owned_by": "openai"},
                {"id": "gpt-a", "display_name": "GPT A"},
                {"id": "gpt-a"}
            ]
        });
        let parsed = parse_models(&openai, "openai-compat", "openai-compat");
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].id, "gpt-a");
        assert_eq!(parsed[0].display_name.as_deref(), Some("GPT A"));
        assert_eq!(parsed[1].owned_by.as_deref(), Some("openai"));

        let ollama = serde_json::json!({
            "models": [
                {"name": "qwen3:8b", "details": {"family": "qwen3"}},
                {"model": "llama3:latest"}
            ]
        });
        let parsed = parse_models(&ollama, "ollama", "ollama");
        assert_eq!(
            parsed.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(),
            ["llama3:latest", "qwen3:8b"]
        );
        assert_eq!(parsed[1].owned_by.as_deref(), Some("qwen3"));

        let gemini = serde_json::json!({
            "models": [
                {"name": "models/gemini-2.5-flash", "displayName": "Gemini 2.5 Flash", "supportedGenerationMethods": ["generateContent"]},
                {"name": "models/embedding-001", "supportedGenerationMethods": ["embedContent"]},
                {"name": "models/gemini-live", "supportedGenerationMethods": ["bidiGenerateContent"]}
            ]
        });
        let parsed = parse_models(&gemini, "gemini-http", "gemini-http");
        assert_eq!(
            parsed.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(),
            ["gemini-2.5-flash", "gemini-live"]
        );
        assert_eq!(
            parsed[0].display_name.as_deref(),
            Some("Gemini 2.5 Flash")
        );
    }

    #[test]
    fn builds_endpoint_candidates_for_known_providers() {
        let openai = Url::parse("https://api.openai.com/v1").unwrap();
        assert_eq!(
            discovery_urls("openai-compat", "openai-compat", &openai)
                .iter()
                .map(Url::as_str)
                .collect::<Vec<_>>(),
            ["https://api.openai.com/v1/models"]
        );
        let root = Url::parse("https://api.deepseek.com").unwrap();
        assert_eq!(
            discovery_urls("deepseek-chat", "deepseek-chat", &root)
                .iter()
                .map(Url::as_str)
                .collect::<Vec<_>>(),
            [
                "https://api.deepseek.com/models",
                "https://api.deepseek.com/v1/models"
            ]
        );
        let ollama = Url::parse("http://127.0.0.1:11434").unwrap();
        assert_eq!(
            discovery_urls("ollama", "ollama", &ollama)[0].as_str(),
            "http://127.0.0.1:11434/api/tags"
        );
        let gemini = Url::parse("https://generativelanguage.googleapis.com").unwrap();
        assert_eq!(
            discovery_urls("gemini-http", "gemini-http", &gemini)[0].as_str(),
            "https://generativelanguage.googleapis.com/v1beta/models"
        );
    }

    #[tokio::test]
    async fn discovers_models_from_local_endpoint_with_bearer_auth() {
        use tokio::{
            io::{AsyncReadExt, AsyncWriteExt},
            net::TcpListener,
        };
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut request = vec![0u8; 4096];
            let read = stream.read(&mut request).await.unwrap();
            let text = String::from_utf8_lossy(&request[..read]).to_ascii_lowercase();
            assert!(text.contains("authorization: bearer test-key"), "{text}");
            assert!(text.contains("get /v1/models "), "{text}");
            let body = r#"{"data":[{"id":"local-a"},{"id":"local-b"}]}"#;
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            stream.write_all(response.as_bytes()).await.unwrap();
        });
        let provider = provider(
            "openai-compat",
            Some(&format!("http://{addr}/v1")),
        );
        let models = discover_models(&provider, &FixedStore(Some("test-key")))
            .await
            .unwrap();
        assert_eq!(
            models.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(),
            ["local-a", "local-b"]
        );
        server.await.unwrap();
    }

    #[tokio::test]
    async fn missing_credentials_are_reported_without_network() {
        struct Missing;
        impl CredentialsStore for Missing {
            fn resolve(
                &self,
                _provider: &ProviderConfig,
            ) -> Result<(Option<SecretValue>, SecretSource), ModelError> {
                Err(ModelError::MissingEnv {
                    variable: "MISSING_TEST_KEY".into(),
                    profile: "test".into(),
                })
            }
            fn store(&self, _name: &str, _value: &SecretValue) -> Result<(), ModelError> {
                Ok(())
            }
            fn remove(&self, _name: &str) -> Result<(), ModelError> {
                Ok(())
            }
        }
        let error = discover_models(
            &provider("openai-compat", Some("https://api.openai.com/v1")),
            &Missing,
        )
        .await
        .unwrap_err();
        assert!(matches!(error, ModelError::MissingEnv { .. }));
    }
}
