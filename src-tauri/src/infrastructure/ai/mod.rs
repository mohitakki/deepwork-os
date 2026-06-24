//! AI provider scaffold (PRD §4.1, Phase 4 roadmap).
//!
//! Defines the `AiProvider` trait boundary and a local mock. **No network egress
//! by default** — a real local Ollama provider is added behind this trait later
//! and is off by default.

use async_trait::async_trait;

use crate::application::error::AppResult;

/// A request for an end-of-day review or schedule suggestion.
#[derive(Debug, Clone)]
pub struct AiPrompt {
    pub system: String,
    pub user: String,
}

/// AI capabilities behind a swappable boundary.
#[async_trait]
pub trait AiProvider: Send + Sync {
    /// Whether the provider is enabled (off by default).
    fn enabled(&self) -> bool;
    /// A short, local, deterministic completion. Mock returns a canned string.
    async fn complete(&self, prompt: &AiPrompt) -> AppResult<String>;
    fn name(&self) -> &'static str;
}

/// The default disabled mock provider — performs no network calls.
#[derive(Default)]
pub struct MockAiProvider;

#[async_trait]
impl AiProvider for MockAiProvider {
    fn enabled(&self) -> bool {
        false
    }

    async fn complete(&self, _prompt: &AiPrompt) -> AppResult<String> {
        Ok("AI provider is disabled (local-only, coming soon).".to_string())
    }

    fn name(&self) -> &'static str {
        "mock-ai"
    }
}
