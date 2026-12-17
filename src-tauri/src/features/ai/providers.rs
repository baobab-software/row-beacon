use super::models::{Answer, Format, Model, Preferences, Provider, Tokens, validate_model};
use super::{invalid_response, provider_error};
use crate::core::errors::{AppError, AppResult, ErrorCode};
use reqwest::header::{HeaderName, HeaderValue, RETRY_AFTER};
use reqwest::{Client, RequestBuilder, Response, StatusCode};
use serde::Serialize;
use serde_json::{Value, json};
use std::time::Duration;
use tokio::time::{Instant, sleep};

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    User,
    Assistant,
}

use serde::Deserialize;

#[derive(Deserialize, Serialize)]
pub struct Message {
    pub role: Role,
    pub content: String,
}

pub struct Generation<'a> {
    pub model: &'a str,
    pub system: &'a str,
    pub messages: &'a [Message],
    pub structured: bool,
}

struct WireRequest {
    stream: bool,
    path: String,
    body: Value,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Framing {
    Sse,
    Ndjson,
}

pub struct Protocol {
    pub client: Client,
}

trait Adapter: Sync {
    fn authentication(
        &self,
        request: RequestBuilder,
        config: &Preferences,
        key: &str,
    ) -> AppResult<RequestBuilder>;
    fn model_path(&self) -> &'static str;
    fn pagination(&self, _page: &Value) -> Option<(&'static str, String)> {
        None
    }
    fn models(&self, page: &Value, config: &Preferences) -> AppResult<Vec<Model>>;
    fn request(&self, config: &Preferences, generation: &Generation<'_>) -> WireRequest;
    fn extract(&self, frame: &Value, stream: bool, output: &mut Output) -> AppResult<()>;
    fn framing(&self) -> Framing {
        Framing::Sse
    }
}

#[derive(Debug, Default)]
pub struct Output {
    pub text: String,
    pub tokens: Tokens,
    done: bool,
}

impl Protocol {
    pub fn new() -> AppResult<Self> {
        let client = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .connect_timeout(Duration::from_secs(8))
            .build()
            .map_err(|_| AppError::internal())?;
        Ok(Self { client })
    }

    pub async fn discover(&self, config: &Preferences, key: &str) -> AppResult<Vec<Model>> {
        let adapter = adapter(config.provider);
        let mut cursor: Option<(&str, String)> = None;
        let mut models = Vec::new();
        for _ in 0..10 {
            let mut url = url::Url::parse(&format!("{}{}", config.endpoint, adapter.model_path()))
                .map_err(|_| AppError::internal())?;
            if let Some((param, token)) = &cursor {
                url.query_pairs_mut().append_pair(param, token);
            }
            let response = send(
                adapter.authentication(self.client.get(url), config, key)?,
                config,
            )
            .await?;
            let page = read_json(response).await?;
            models.extend(adapter.models(&page, config)?);
            let next = adapter.pagination(&page);
            if next.is_none() || next == cursor {
                break;
            }
            cursor = next;
        }
        models.sort_unstable_by(|a, b| a.id.cmp(&b.id));
        models.dedup_by(|a, b| a.id == b.id);
        Ok(models)
    }

    pub async fn generate(
        &self,
        config: &Preferences,
        key: &str,
        generation: &Generation<'_>,
        mut progress: impl FnMut(&str, usize),
    ) -> AppResult<Output> {
        validate_model(config.provider, generation.model)?;
        let adapter = adapter(config.provider);
        let wire = adapter.request(config, generation);
        let request = self
            .client
            .post(format!("{}{}", config.endpoint, wire.path))
            .json(&wire.body);
        let mut response = send(adapter.authentication(request, config, key)?, config).await?;
        let mut output = Output::default();
        if !wire.stream {
            adapter.extract(&read_json(response).await?, false, &mut output)?;
        } else {
            let mut pending = Vec::new();
            let mut received = 0;
            let mut sse = Vec::new();
            while let Some(chunk) = response.chunk().await.map_err(transport_error)? {
                received += chunk.len();
                if received > 2_000_000 {
                    return Err(invalid_response());
                }
                pending.extend_from_slice(&chunk);
                let lines = pending.split_inclusive(|b| *b == b'\n');
                let mut consumed = 0;
                for line in lines {
                    if line.last() != Some(&b'\n') {
                        break;
                    }
                    consumed += line.len();
                    let line = std::str::from_utf8(line)
                        .map_err(|_| invalid_response())?
                        .trim_end_matches(['\r', '\n']);
                    let before = output.text.len();
                    match adapter.framing() {
                        Framing::Ndjson if !line.trim().is_empty() => {
                            extract_frame(adapter, line, &mut output)?
                        }
                        Framing::Sse if line.is_empty() && !sse.is_empty() => {
                            extract_frame(adapter, &sse.join("\n"), &mut output)?;
                            sse.clear();
                        }
                        Framing::Sse => {
                            if let Some(data) = line.strip_prefix("data:") {
                                sse.push(data.strip_prefix(' ').unwrap_or(data).to_owned());
                            }
                        }
                        _ => {}
                    }
                    if output.text.len() > 64_000 {
                        return Err(invalid_response());
                    }
                    if output.text.len() != before {
                        progress(&output.text[before..], output.text.len());
                    }
                }
                pending.drain(..consumed);
            }
            if adapter.framing() == Framing::Ndjson && !pending.is_empty() {
                let line = std::str::from_utf8(&pending).map_err(|_| invalid_response())?;
                if !line.trim().is_empty() {
                    extract_frame(adapter, line, &mut output)?;
                }
            }
            if !sse.is_empty() || !output.done {
                return Err(invalid_response());
            }
        }
        if output.text.trim().is_empty() || output.text.len() > 64_000 {
            return Err(invalid_response());
        }
        Ok(output)
    }
}

fn adapter(provider: Provider) -> &'static dyn Adapter {
    match provider {
        Provider::Groq | Provider::Openai | Provider::Custom => &Compatible,
        Provider::Ollama => &Ollama,
        Provider::Anthropic => &Anthropic,
        Provider::Gemini => &Gemini,
    }
}

fn secret_header(
    request: RequestBuilder,
    name: &'static str,
    key: &str,
) -> AppResult<RequestBuilder> {
    let mut value = HeaderValue::from_str(key)
        .map_err(|_| AppError::validation("The API key contains invalid characters."))?;
    value.set_sensitive(true);
    Ok(request.header(HeaderName::from_static(name), value))
}

fn bearer(request: RequestBuilder, key: &str) -> AppResult<RequestBuilder> {
    if key.is_empty() {
        return Ok(request);
    }
    let header = zeroize::Zeroizing::new(format!("Bearer {key}"));
    secret_header(request, "authorization", &header)
}

fn transport_error(error: reqwest::Error) -> AppError {
    if error.is_timeout() {
        AppError::new(ErrorCode::AiTimeout, "The AI provider request timed out.")
    } else {
        provider_error("Could not communicate with the AI provider.")
    }
}

fn retry_after(response: &Response) -> Option<Duration> {
    let header = response.headers().get(RETRY_AFTER)?.to_str().ok()?.trim();
    let seconds = header.parse::<u64>().ok().or_else(|| {
        chrono::DateTime::parse_from_rfc2822(header)
            .ok()
            .map(|date| (date.timestamp() - chrono::Utc::now().timestamp()).max(0) as u64)
    })?;
    Some(Duration::from_secs(seconds))
}

async fn send(request: RequestBuilder, config: &Preferences) -> AppResult<Response> {
    let timeout = Duration::from_secs(config.timeout_seconds);
    let deadline = Instant::now() + timeout;
    let retry = if config.provider == Provider::Groq {
        request.try_clone()
    } else {
        None
    };
    let mut response = request
        .timeout(timeout)
        .send()
        .await
        .map_err(transport_error)?;
    if let Some(retry) = retry
        && matches!(response.status().as_u16(), 498 | 500 | 502 | 503)
    {
        let delay = retry_after(&response).unwrap_or(Duration::from_millis(750));
        let remaining = deadline.saturating_duration_since(Instant::now());
        if delay <= Duration::from_secs(3)
            && remaining.saturating_sub(delay) >= Duration::from_secs(2)
        {
            drop(response);
            sleep(delay).await;
            response = retry
                .timeout(deadline.saturating_duration_since(Instant::now()))
                .send()
                .await
                .map_err(transport_error)?;
        }
    }
    if response.status().is_success() {
        return Ok(response);
    }
    Err(http_error(&response, config.provider))
}

fn http_error(response: &Response, provider: Provider) -> AppError {
    let status = response.status();
    let retry_after = retry_after(response);
    let wait = || {
        retry_after.map_or_else(
            || "Try again later.".into(),
            |delay| format!("Retry after {} seconds.", delay.as_secs()),
        )
    };
    let mut error = match status {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => AppError::new(
            ErrorCode::AuthenticationFailed,
            "The provider rejected the credentials or model permissions.",
        ),
        StatusCode::NOT_FOUND => AppError::new(
            ErrorCode::AiUnavailable,
            "This provider endpoint or model is unavailable. Check the address or select another model.",
        ),
        StatusCode::REQUEST_TIMEOUT | StatusCode::GATEWAY_TIMEOUT => AppError::new(
            ErrorCode::AiTimeout,
            "The provider timed out while handling the request.",
        ),
        StatusCode::TOO_MANY_REQUESTS => AppError::new(
            ErrorCode::AiRateLimited,
            if retry_after.is_some() {
                format!("The provider rate limit was reached. {}", wait())
            } else {
                "The provider rate or quota limit was reached. Check your quota before trying again.".into()
            },
        ),
        StatusCode::PAYLOAD_TOO_LARGE => provider_error(
            "The provider rejected the request size. Shorten the conversation or reduce the schema context.",
        ),
        StatusCode::BAD_REQUEST | StatusCode::UNPROCESSABLE_ENTITY => provider_error(
            "The provider rejected this request. Check the model ID and structured output or streaming preferences.",
        ),
        status if provider == Provider::Groq && status.as_u16() == 498 => AppError::new(
            ErrorCode::AiProviderUnavailable,
            format!("Groq has reached its capacity for this request. {}", wait()),
        ),
        status if status.is_server_error() => AppError::new(
            ErrorCode::AiProviderUnavailable,
            format!("The provider could not complete the request. {}", wait()),
        ),
        status if status.is_redirection() => {
            provider_error("The provider redirected the request. Check the configured endpoint.")
        }
        _ => provider_error("The provider rejected the request."),
    };
    error.http_status = Some(status.as_u16());
    error.message = format!("HTTP {}. {}", status.as_u16(), error.message);
    error
}

async fn read_json(mut response: Response) -> AppResult<Value> {
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(transport_error)? {
        if bytes.len() + chunk.len() > 2_000_000 {
            return Err(invalid_response());
        }
        bytes.extend_from_slice(&chunk);
    }
    let value: Value = serde_json::from_slice(&bytes).map_err(|_| invalid_response())?;
    check_error(&value)?;
    Ok(value)
}

fn extract_frame(adapter: &dyn Adapter, data: &str, output: &mut Output) -> AppResult<()> {
    if data == "[DONE]" {
        output.done = true;
        return Ok(());
    }
    let value = serde_json::from_str(data).map_err(|_| invalid_response())?;
    check_error(&value)?;
    adapter.extract(&value, true, output)
}

fn check_error(value: &Value) -> AppResult<()> {
    let error = &value["error"];
    if error.is_null() {
        return Ok(());
    }
    Err(match error["type"].as_str() {
        Some("rate_limit_error") => AppError::new(
            ErrorCode::AiRateLimited,
            "The provider rate limit was reached.",
        ),
        Some("authentication_error" | "permission_error") => AppError::new(
            ErrorCode::AuthenticationFailed,
            "The provider rejected the credentials or model permissions.",
        ),
        _ => provider_error("The provider reported an error during generation."),
    })
}

fn model_list(
    page: &Value,
    field: &str,
    mut to_model: impl FnMut(&Value) -> Option<Model>,
) -> AppResult<Vec<Model>> {
    Ok(page[field]
        .as_array()
        .ok_or_else(invalid_response)?
        .iter()
        .filter_map(&mut to_model)
        .collect())
}

fn model(id: &str, name: Option<&str>) -> Model {
    Model {
        id: id.to_owned(),
        name: name.unwrap_or(id).to_owned(),
        context_tokens: None,
        text: None,
        structured: None,
        streaming: None,
        status: "listed",
    }
}

fn openai_messages(input: &Generation<'_>) -> Vec<Value> {
    let mut messages = vec![json!({"role":"system","content":input.system})];
    messages.extend(input.messages.iter().map(|message| json!(message)));
    messages
}

fn push_text(output: &mut Output, text: &Value) {
    if let Some(text) = text.as_str() {
        output.text.push_str(text);
    }
}

struct Compatible;

impl Adapter for Compatible {
    fn authentication(
        &self,
        request: RequestBuilder,
        _: &Preferences,
        key: &str,
    ) -> AppResult<RequestBuilder> {
        bearer(request, key)
    }
    fn model_path(&self) -> &'static str {
        "/models"
    }
    fn models(&self, page: &Value, config: &Preferences) -> AppResult<Vec<Model>> {
        model_list(page, "data", |entry| {
            let mut model = model(
                entry["id"].as_str()?,
                entry["display_name"].as_str().or(entry["name"].as_str()),
            );
            model.context_tokens = entry["context_window"]
                .as_u64()
                .or(entry["context_length"].as_u64());
            model.status = if entry["active"] == false {
                "unavailable"
            } else {
                "listed"
            };
            if config.provider == Provider::Openai
                && [
                    "embedding",
                    "moderation",
                    "whisper",
                    "tts",
                    "realtime",
                    "image",
                ]
                .iter()
                .any(|part| model.id.contains(part))
            {
                model.text = Some(false);
            }
            Some(model)
        })
    }
    fn request(&self, config: &Preferences, input: &Generation<'_>) -> WireRequest {
        let cap = if config.provider == Provider::Custom {
            "max_tokens"
        } else {
            "max_completion_tokens"
        };
        let schema = input.structured && config.format == Format::Schema;
        let stream = config.stream && !(config.provider == Provider::Groq && schema);
        let mut body =
            json!({"model":input.model,"messages":openai_messages(input),"stream":stream});
        body[cap] = json!(2048);
        if config.provider == Provider::Openai {
            body["store"] = json!(false);
            if stream {
                body["stream_options"] = json!({"include_usage":true});
            }
        }
        if schema {
            body["response_format"] = json!({"type":"json_schema","json_schema":{"name":"rowbeacon_answer","strict":true,"schema":Answer::schema()}});
        } else if config.provider == Provider::Groq && input.structured && !stream {
            body["response_format"] = json!({"type":"json_object"});
        }
        WireRequest {
            stream,
            path: "/chat/completions".into(),
            body,
        }
    }
    fn extract(&self, frame: &Value, stream: bool, output: &mut Output) -> AppResult<()> {
        let choice = &frame["choices"][0];
        if !choice["finish_reason"].is_null() && choice["finish_reason"] != "stop" {
            return Err(invalid_response());
        }
        let message = &choice[if stream { "delta" } else { "message" }];
        if !message["refusal"].is_null() || !message["tool_calls"].is_null() {
            return Err(invalid_response());
        }
        push_text(output, &message["content"]);
        let usage = frame
            .get("usage")
            .filter(|usage| !usage.is_null())
            .or_else(|| frame.pointer("/x_groq/usage"))
            .unwrap_or(&Value::Null);
        output.tokens.update(
            usage["prompt_tokens"].as_u64(),
            usage["completion_tokens"].as_u64(),
        );
        Ok(())
    }
}

struct Ollama;

impl Adapter for Ollama {
    fn authentication(
        &self,
        request: RequestBuilder,
        _: &Preferences,
        key: &str,
    ) -> AppResult<RequestBuilder> {
        bearer(request, key)
    }
    fn model_path(&self) -> &'static str {
        "/api/tags"
    }
    fn models(&self, page: &Value, _: &Preferences) -> AppResult<Vec<Model>> {
        model_list(page, "models", |entry| {
            let mut model = model(
                entry["model"].as_str().or(entry["name"].as_str())?,
                entry["name"].as_str(),
            );
            model.status = if entry["remote_host"]
                .as_str()
                .is_some_and(|host| !host.is_empty())
            {
                "remote"
            } else {
                "installed"
            };
            Some(model)
        })
    }
    fn request(&self, config: &Preferences, input: &Generation<'_>) -> WireRequest {
        let mut body = json!({"model":input.model,"messages":openai_messages(input),"stream":config.stream,"options":{"num_predict":2048}});
        if input.structured && config.format == Format::Schema {
            body["format"] = Answer::schema();
        }
        WireRequest {
            stream: config.stream,
            path: "/api/chat".into(),
            body,
        }
    }
    fn extract(&self, frame: &Value, _stream: bool, output: &mut Output) -> AppResult<()> {
        if !frame["message"]["tool_calls"].is_null()
            || frame["done_reason"]
                .as_str()
                .is_some_and(|reason| reason != "stop")
        {
            return Err(invalid_response());
        }
        push_text(output, &frame["message"]["content"]);
        output.tokens.update(
            frame["prompt_eval_count"].as_u64(),
            frame["eval_count"].as_u64(),
        );
        output.done |= frame["done"] == true;
        Ok(())
    }
    fn framing(&self) -> Framing {
        Framing::Ndjson
    }
}

struct Anthropic;

impl Adapter for Anthropic {
    fn authentication(
        &self,
        request: RequestBuilder,
        config: &Preferences,
        key: &str,
    ) -> AppResult<RequestBuilder> {
        secret_header(
            request.header(
                "anthropic-version",
                config.anthropic_version.as_deref().unwrap_or("2023-06-01"),
            ),
            "x-api-key",
            key,
        )
    }
    fn model_path(&self) -> &'static str {
        "/models"
    }
    fn pagination(&self, page: &Value) -> Option<(&'static str, String)> {
        (page["has_more"] == true).then_some(())?;
        Some(("after_id", page["last_id"].as_str()?.to_owned()))
    }
    fn models(&self, page: &Value, _: &Preferences) -> AppResult<Vec<Model>> {
        model_list(page, "data", |entry| {
            let mut model = model(entry["id"].as_str()?, entry["display_name"].as_str());
            model.text = Some(true);
            model.streaming = Some(true);
            model.structured = entry
                .pointer("/capabilities/structured_outputs/supported")
                .and_then(Value::as_bool);
            model.context_tokens = entry["max_input_tokens"].as_u64();
            Some(model)
        })
    }
    fn request(&self, config: &Preferences, input: &Generation<'_>) -> WireRequest {
        let mut body = json!({"model":input.model,"system":input.system,"messages":input.messages,"stream":config.stream,"max_tokens":2048});
        if input.structured && config.format == Format::Schema {
            body["output_config"] =
                json!({"format":{"type":"json_schema","schema":Answer::schema()}});
        }
        WireRequest {
            stream: config.stream,
            path: "/messages".into(),
            body,
        }
    }
    fn extract(&self, frame: &Value, stream: bool, output: &mut Output) -> AppResult<()> {
        let usage = frame
            .get("usage")
            .or_else(|| frame.pointer("/message/usage"))
            .unwrap_or(&Value::Null);
        output.tokens.update(
            usage["input_tokens"].as_u64(),
            usage["output_tokens"].as_u64(),
        );
        let stop = frame["stop_reason"]
            .as_str()
            .or(frame.pointer("/delta/stop_reason").and_then(Value::as_str));
        if stop.is_some_and(|reason| reason != "end_turn" && reason != "stop_sequence") {
            return Err(invalid_response());
        }
        if !stream {
            for block in frame["content"].as_array().ok_or_else(invalid_response)? {
                if block["type"] == "text" {
                    push_text(output, &block["text"]);
                }
            }
        } else {
            match frame["type"].as_str() {
                Some("content_block_delta") if frame["delta"]["type"] == "text_delta" => {
                    push_text(output, &frame["delta"]["text"])
                }
                Some("content_block_start") if frame["content_block"]["type"] == "text" => {
                    push_text(output, &frame["content_block"]["text"])
                }
                Some("message_stop") => output.done = true,
                _ => {}
            }
        }
        Ok(())
    }
}

struct Gemini;

impl Adapter for Gemini {
    fn authentication(
        &self,
        request: RequestBuilder,
        _: &Preferences,
        key: &str,
    ) -> AppResult<RequestBuilder> {
        secret_header(request, "x-goog-api-key", key)
    }
    fn model_path(&self) -> &'static str {
        "/models"
    }
    fn pagination(&self, page: &Value) -> Option<(&'static str, String)> {
        Some(("pageToken", page["nextPageToken"].as_str()?.to_owned()))
    }
    fn models(&self, page: &Value, _: &Preferences) -> AppResult<Vec<Model>> {
        model_list(page, "models", |entry| {
            let id = entry["name"].as_str()?.strip_prefix("models/")?;
            let mut model = model(id, entry["displayName"].as_str());
            model.context_tokens = entry["inputTokenLimit"].as_u64();
            model.text = entry["supportedGenerationMethods"]
                .as_array()
                .map(|methods| methods.iter().any(|method| method == "generateContent"));
            Some(model)
        })
    }
    fn request(&self, config: &Preferences, input: &Generation<'_>) -> WireRequest {
        let method = if config.stream {
            "streamGenerateContent?alt=sse"
        } else {
            "generateContent"
        };
        let contents: Vec<Value> = input
            .messages
            .iter()
            .map(|message| {
                let role = match message.role {
                    Role::User => "user",
                    Role::Assistant => "model",
                };
                json!({"role":role,"parts":[{"text":message.content}]})
            })
            .collect();
        let mut body = json!({"systemInstruction":{"parts":[{"text":input.system}]},"contents":contents,"generationConfig":{"maxOutputTokens":2048}});
        if input.structured && config.format == Format::Schema {
            body["generationConfig"]["responseMimeType"] = json!("application/json");
            body["generationConfig"]["responseJsonSchema"] = Answer::schema();
        }
        WireRequest {
            stream: config.stream,
            path: format!("/models/{}:{method}", input.model),
            body,
        }
    }
    fn extract(&self, frame: &Value, _: bool, output: &mut Output) -> AppResult<()> {
        let candidate = &frame["candidates"][0];
        if !frame["promptFeedback"]["blockReason"].is_null() {
            return Err(invalid_response());
        }
        if let Some(reason) = candidate["finishReason"].as_str() {
            if reason != "STOP" {
                return Err(invalid_response());
            }
            output.done = true;
        }
        if let Some(parts) = candidate["content"]["parts"].as_array() {
            for part in parts {
                if part["thought"] != true {
                    push_text(output, &part["text"]);
                }
            }
        }
        let usage = &frame["usageMetadata"];
        output.tokens.update(
            usage["promptTokenCount"].as_u64(),
            usage["candidatesTokenCount"].as_u64().map(|tokens| {
                tokens.saturating_add(usage["thoughtsTokenCount"].as_u64().unwrap_or(0))
            }),
        );
        Ok(())
    }
}
