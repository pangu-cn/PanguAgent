use async_trait::async_trait;
use pangu_boundary::ModelConfig;
use pangu_budget::PricePerMtok;
use pangu_core::{Message, PanguError, Role, TokenUsage, ToolCall, ToolSpec};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChatRequest {
    pub model: String,
    pub messages: Vec<Message>,
    pub tools: Vec<ToolSpec>,
    pub max_output_tokens: u64,
}

#[derive(Clone, Debug)]
pub struct ChatResponse {
    pub message: Message,
    pub usage: TokenUsage,
    pub serving_provider: String,
    pub serving_model: String,
    pub price_per_mtok: Option<PricePerMtok>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModelPreset {
    pub provider: String,
    pub model: String,
    pub base_url: String,
    pub context_window: u64,
    pub max_output_tokens: u64,
    pub supports_tools: bool,
    pub input_usd_per_mtok: f64,
    pub output_usd_per_mtok: f64,
}

pub fn lookup_preset(provider: &str, model: &str) -> Option<ModelPreset> {
    let presets = [
        ModelPreset {
            provider: "deepseek".into(),
            model: "deepseek-chat".into(),
            base_url: "https://api.deepseek.com/v1".into(),
            context_window: 128_000,
            max_output_tokens: 8_192,
            supports_tools: true,
            input_usd_per_mtok: 0.27,
            output_usd_per_mtok: 1.10,
        },
        ModelPreset {
            provider: "openai".into(),
            model: "gpt-4.1-mini".into(),
            base_url: "https://api.openai.com/v1".into(),
            context_window: 1_047_576,
            max_output_tokens: 32_768,
            supports_tools: true,
            input_usd_per_mtok: 0.40,
            output_usd_per_mtok: 1.60,
        },
        ModelPreset {
            provider: "openai".into(),
            model: "gpt-4o-mini".into(),
            base_url: "https://api.openai.com/v1".into(),
            context_window: 128_000,
            max_output_tokens: 16_384,
            supports_tools: true,
            input_usd_per_mtok: 0.15,
            output_usd_per_mtok: 0.60,
        },
    ];
    presets
        .into_iter()
        .find(|p| p.provider == provider && p.model == model)
}

pub fn model_price(provider: &str, model: &str) -> Option<PricePerMtok> {
    lookup_preset(provider, model).map(|p| PricePerMtok {
        input_usd: p.input_usd_per_mtok,
        output_usd: p.output_usd_per_mtok,
    })
}

pub fn provider_registry() -> Vec<ModelPreset> {
    ["deepseek-chat"]
        .into_iter()
        .filter_map(|m| lookup_preset("deepseek", m))
        .chain(
            ["gpt-4.1-mini", "gpt-4o-mini"]
                .into_iter()
                .filter_map(|m| lookup_preset("openai", m)),
        )
        .collect()
}

#[async_trait]
pub trait Provider: Send + Sync {
    fn provider_name(&self) -> String;
    fn model_name(&self) -> String;
    fn context_window(&self) -> u64;
    fn price_per_mtok(&self) -> Option<PricePerMtok>;
    fn fallback_chain(&self) -> Vec<String> {
        Vec::new()
    }
    fn identity(&self) -> String {
        format!("{}:{}", self.provider_name(), self.model_name())
    }
    async fn chat(&self, request: ChatRequest) -> Result<ChatResponse, PanguError>;
}

pub struct OpenAiCompatibleProvider {
    client: reqwest::Client,
    base_url: String,
    model: String,
    provider: String,
    api_key: String,
    price: Option<PricePerMtok>,
    context_window: u64,
}

impl OpenAiCompatibleProvider {
    pub fn from_model_config(cfg: &ModelConfig) -> Result<Arc<Self>, PanguError> {
        Self::build(
            &cfg.provider,
            &cfg.model,
            cfg.base_url.as_deref(),
            cfg.api_key_env.as_deref(),
            cfg.input_usd_per_mtok,
            cfg.output_usd_per_mtok,
            cfg.context_window_tokens,
        )
    }

    pub fn from_fallback(
        cfg: &pangu_boundary::FallbackModelConfig,
    ) -> Result<Arc<Self>, PanguError> {
        Self::build(
            &cfg.provider,
            &cfg.model,
            cfg.base_url.as_deref(),
            cfg.api_key_env.as_deref(),
            cfg.input_usd_per_mtok,
            cfg.output_usd_per_mtok,
            None,
        )
    }

    fn build(
        provider: &str,
        model: &str,
        base_url: Option<&str>,
        key_env: Option<&str>,
        input_price: Option<f64>,
        output_price: Option<f64>,
        context_override: Option<u64>,
    ) -> Result<Arc<Self>, PanguError> {
        let preset = lookup_preset(provider, model).ok_or_else(|| {
            PanguError::Config(format!(
                "unknown provider/model `{provider}/{model}` not in registry"
            ))
        })?;
        if !preset.supports_tools {
            return Err(PanguError::Config(format!(
                "model {model} does not support tool calling"
            )));
        }
        let env_name = key_env.map(str::to_string).unwrap_or_else(|| {
            if provider == "deepseek" {
                "DEEPSEEK_API_KEY".into()
            } else {
                "OPENAI_API_KEY".into()
            }
        });
        if env_name.is_empty() {
            return Err(PanguError::Config("api_key_env must not be empty".into()));
        }
        let api_key = std::env::var(&env_name).map_err(|_| {
            PanguError::Config(format!(
                "missing required API key environment variable {env_name}"
            ))
        })?;
        if api_key.trim().is_empty() {
            return Err(PanguError::Config(format!(
                "API key environment variable {env_name} is empty"
            )));
        }
        let price = match (input_price, output_price) {
            (Some(i), Some(o)) => Some(PricePerMtok {
                input_usd: i,
                output_usd: o,
            }),
            (None, None) => Some(PricePerMtok {
                input_usd: preset.input_usd_per_mtok,
                output_usd: preset.output_usd_per_mtok,
            }),
            _ => {
                return Err(PanguError::Config(
                    "explicit model pricing requires both input and output USD per MTok".into(),
                ))
            }
        };
        let context_window = context_override.unwrap_or(preset.context_window);
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(120))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|e| PanguError::Config(e.to_string()))?;
        Ok(Arc::new(Self {
            client,
            base_url: base_url
                .unwrap_or(&preset.base_url)
                .trim_end_matches('/')
                .to_string(),
            model: model.to_string(),
            provider: provider.to_string(),
            api_key,
            price,
            context_window,
        }))
    }

    /// 本地 TCP mock server 测试可注入自定义 base_url 与价格，不需外部网络。
    pub fn for_test(
        base_url: impl Into<String>,
        model: impl Into<String>,
        api_key: impl Into<String>,
        price: PricePerMtok,
        context_window: u64,
    ) -> Self {
        Self {
            client: reqwest::Client::builder()
                .timeout(Duration::from_secs(5))
                .build()
                .expect("valid test client"),
            base_url: base_url.into().trim_end_matches('/').into(),
            model: model.into(),
            provider: "openai-mock".into(),
            api_key: api_key.into(),
            price: Some(price),
            context_window,
        }
    }
}

#[async_trait]
impl Provider for OpenAiCompatibleProvider {
    fn provider_name(&self) -> String {
        self.provider.clone()
    }
    fn model_name(&self) -> String {
        self.model.clone()
    }
    fn context_window(&self) -> u64 {
        self.context_window
    }
    fn price_per_mtok(&self) -> Option<PricePerMtok> {
        self.price
    }

    async fn chat(&self, request: ChatRequest) -> Result<ChatResponse, PanguError> {
        let tools: Vec<serde_json::Value> = request.tools.iter().map(|t| serde_json::json!({
            "type": "function",
            "function": { "name": t.name, "description": t.description, "parameters": t.parameters }
        })).collect();
        let messages: Vec<serde_json::Value> = request
            .messages
            .iter()
            .map(openai_message)
            .collect::<Result<_, _>>()?;
        let mut body = serde_json::json!({ "model": self.model, "messages": messages, "max_tokens": request.max_output_tokens });
        if !tools.is_empty() {
            body["tools"] = serde_json::Value::Array(tools);
            body["tool_choice"] = serde_json::json!("auto");
        }
        let response = self
            .client
            .post(format!("{}/chat/completions", self.base_url))
            .bearer_auth(&self.api_key)
            .json(&body)
            .send()
            .await
            .map_err(|e| PanguError::Unavailable(format!("provider transport error: {e}")))?;
        let status = response.status();
        let bytes = response
            .bytes()
            .await
            .map_err(|e| PanguError::Unavailable(format!("provider body error: {e}")))?;
        if !status.is_success() {
            let preview: String = String::from_utf8_lossy(&bytes[..bytes.len().min(1024)]).into();
            return Err(PanguError::Unavailable(format!(
                "provider HTTP {}: {}",
                status.as_u16(),
                pangu_boundary::redact_text(&preview)
            )));
        }
        parse_openai_response(&bytes, &self.provider, &self.model, self.price)
    }
}

fn openai_message(m: &Message) -> Result<serde_json::Value, PanguError> {
    match m.role {
        Role::Tool => Ok(
            serde_json::json!({ "role": "tool", "tool_call_id": m.tool_call_id.as_ref().map(|id| id.as_str()).unwrap_or(""), "content": m.content }),
        ),
        Role::Assistant if !m.tool_calls.is_empty() => {
            let calls: Vec<_> = m.tool_calls.iter().map(|c| serde_json::json!({ "id": c.id.as_str(), "type": "function", "function": { "name": c.name, "arguments": c.arguments.to_string() } })).collect();
            Ok(
                serde_json::json!({ "role": "assistant", "content": m.content, "tool_calls": calls }),
            )
        }
        Role::System => Ok(serde_json::json!({ "role": "system", "content": m.content })),
        Role::User => Ok(serde_json::json!({ "role": "user", "content": m.content })),
        Role::Assistant => Ok(serde_json::json!({ "role": "assistant", "content": m.content })),
    }
}

fn parse_openai_response(
    bytes: &[u8],
    provider: &str,
    model: &str,
    price: Option<PricePerMtok>,
) -> Result<ChatResponse, PanguError> {
    let value: serde_json::Value = serde_json::from_slice(bytes)
        .map_err(|e| PanguError::Unavailable(format!("provider returned invalid JSON: {e}")))?;
    let msg = value
        .get("choices")
        .and_then(|v| v.get(0))
        .and_then(|c| c.get("message"))
        .ok_or_else(|| {
            PanguError::Unavailable("provider response missing choices[0].message".into())
        })?;
    let mut tool_calls = Vec::new();
    if let Some(calls) = msg.get("tool_calls").and_then(|v| v.as_array()) {
        for tc in calls {
            let f = tc
                .get("function")
                .ok_or_else(|| PanguError::Unavailable("tool_call missing function".into()))?;
            let name = f
                .get("name")
                .and_then(|v| v.as_str())
                .ok_or_else(|| PanguError::Unavailable("tool_call missing function.name".into()))?;
            let args_str = f.get("arguments").and_then(|v| v.as_str()).unwrap_or("{}");
            let arguments = serde_json::from_str(args_str).map_err(|e| {
                PanguError::Unavailable(format!("tool_call arguments not valid JSON: {e}"))
            })?;
            let id = tc
                .get("id")
                .and_then(|v| v.as_str())
                .map(str::to_string)
                .unwrap_or_else(|| pangu_core::ToolCallId::new().to_string());
            tool_calls.push(ToolCall {
                id: pangu_core::ToolCallId::from_string(id),
                name: name.to_string(),
                arguments,
            });
        }
    }
    let content = msg
        .get("content")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let u = value.get("usage");
    let usage = TokenUsage {
        input_tokens: u
            .and_then(|u| u.get("prompt_tokens"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0),
        output_tokens: u
            .and_then(|u| u.get("completion_tokens"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0),
        cache_read_tokens: u
            .and_then(|u| u.get("prompt_tokens_details"))
            .and_then(|v| v.get("cached_tokens"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0),
    };
    Ok(ChatResponse {
        message: Message {
            role: Role::Assistant,
            content,
            tool_calls,
            tool_call_id: None,
            is_error: false,
        },
        usage,
        serving_provider: provider.into(),
        serving_model: model.into(),
        price_per_mtok: price,
    })
}

/// Scripted provider for tests and `--demo`; never opens network connections.
pub struct MockProvider {
    script: Mutex<VecDeque<Result<ChatResponse, PanguError>>>,
    context_window: u64,
    price: Option<PricePerMtok>,
}
impl MockProvider {
    pub fn new(messages: Vec<Message>) -> Self {
        Self {
            script: Mutex::new(
                messages
                    .into_iter()
                    .map(|message| Ok(Self::response(message)))
                    .collect(),
            ),
            context_window: 1_000_000,
            price: Some(PricePerMtok {
                input_usd: 0.01,
                output_usd: 0.02,
            }),
        }
    }
    pub fn from_results(steps: Vec<Result<ChatResponse, PanguError>>) -> Self {
        Self {
            script: Mutex::new(steps.into()),
            context_window: 1_000_000,
            price: Some(PricePerMtok {
                input_usd: 0.01,
                output_usd: 0.02,
            }),
        }
    }
    pub fn with_limits(mut self, context_window: u64, price: Option<PricePerMtok>) -> Self {
        self.context_window = context_window;
        self.price = price;
        self
    }
    fn response(message: Message) -> ChatResponse {
        ChatResponse {
            message,
            usage: TokenUsage {
                input_tokens: 100,
                output_tokens: 40,
                cache_read_tokens: 0,
            },
            serving_provider: "mock".into(),
            serving_model: "scripted".into(),
            price_per_mtok: Some(PricePerMtok {
                input_usd: 0.01,
                output_usd: 0.02,
            }),
        }
    }
}
#[async_trait]
impl Provider for MockProvider {
    fn provider_name(&self) -> String {
        "mock".into()
    }
    fn model_name(&self) -> String {
        "scripted".into()
    }
    fn context_window(&self) -> u64 {
        self.context_window
    }
    fn price_per_mtok(&self) -> Option<PricePerMtok> {
        self.price
    }
    async fn chat(&self, _request: ChatRequest) -> Result<ChatResponse, PanguError> {
        let mut q = self
            .script
            .lock()
            .map_err(|_| PanguError::Integrity("mock provider poisoned".into()))?;
        q.pop_front().unwrap_or_else(|| {
            Err(PanguError::Unavailable(
                "MockProvider script exhausted".into(),
            ))
        })
    }
}

/// 顺序 fallback：每次失败和切换都发事件，绝不静默；链耗尽后失败且不回跳主 provider。
pub struct FallbackProvider {
    candidates: Vec<Arc<dyn Provider>>,
    chain_labels: Vec<String>,
    sink: Arc<dyn pangu_core::EventSink>,
}
impl FallbackProvider {
    pub fn new(
        primary: Arc<dyn Provider>,
        fallbacks: Vec<Arc<dyn Provider>>,
        sink: Arc<dyn pangu_core::EventSink>,
    ) -> Result<Arc<Self>, PanguError> {
        let mut labels = Vec::new();
        let mut identities = BTreeSet::new();
        identities.insert(primary.identity());
        labels.push(primary.identity());
        for f in &fallbacks {
            if !identities.insert(f.identity()) {
                return Err(PanguError::Config(format!(
                    "duplicate fallback candidate {}",
                    f.identity()
                )));
            }
            labels.push(f.identity());
        }
        if labels.len() < 2 {
            return Err(PanguError::Config(
                "FallbackProvider requires at least one fallback candidate".into(),
            ));
        }
        Ok(Arc::new(Self {
            candidates: std::iter::once(primary).chain(fallbacks).collect(),
            chain_labels: labels,
            sink,
        }))
    }
}
#[async_trait]
impl Provider for FallbackProvider {
    fn provider_name(&self) -> String {
        self.candidates
            .first()
            .map(|p| p.provider_name())
            .unwrap_or_default()
    }
    fn model_name(&self) -> String {
        self.candidates
            .first()
            .map(|p| p.model_name())
            .unwrap_or_default()
    }
    fn context_window(&self) -> u64 {
        self.candidates
            .iter()
            .map(|p| p.context_window())
            .min()
            .unwrap_or(0)
    }
    fn price_per_mtok(&self) -> Option<PricePerMtok> {
        self.candidates.first().and_then(|p| p.price_per_mtok())
    }
    fn fallback_chain(&self) -> Vec<String> {
        self.chain_labels.iter().skip(1).cloned().collect()
    }
    async fn chat(&self, request: ChatRequest) -> Result<ChatResponse, PanguError> {
        let mut last_err = None;
        for (idx, candidate) in self.candidates.iter().enumerate() {
            let mut req = request.clone();
            req.model = candidate.model_name();
            match candidate.chat(req).await {
                Ok(mut response) => {
                    if idx > 0 {
                        let from = self.candidates[idx - 1].identity();
                        let to = candidate.identity();
                        self.sink.emit(pangu_core::Event::ProviderSwitched {
                            from,
                            to,
                            model: response.serving_model.clone(),
                        })?;
                    }
                    response.serving_provider = candidate.provider_name();
                    response.serving_model = candidate.model_name();
                    return Ok(response);
                }
                Err(err) => {
                    self.sink.emit(pangu_core::Event::Note {
                        message: format!(
                            "provider {} failed: {}",
                            candidate.identity(),
                            pangu_boundary::redact_text(&err.to_string())
                        ),
                    })?;
                    last_err = Some(err);
                }
            }
        }
        Err(PanguError::Unavailable(format!(
            "all frozen provider fallback candidates failed; last error: {:?}",
            last_err.map(|e: PanguError| e.to_string())
        )))
    }
}
