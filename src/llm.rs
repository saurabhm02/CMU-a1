use anyhow::Result;
use async_openai::types::chat::{
    ChatCompletionRequestMessage, ChatCompletionResponseMessage, ChatCompletionTools,
    CreateChatCompletionRequestArgs,
};
use async_openai::{Client, config::OpenAIConfig};

pub struct LlmClient {
    client: Client<OpenAIConfig>,
    model: String,
}

impl LlmClient {
    pub fn new(
        model: impl Into<String>,
        base_url: Option<String>,
        api_key: Option<String>,
    ) -> Self {
        let mut config = OpenAIConfig::new();

        if let Some(url) = base_url {
            config = config.with_api_base(url);
        }

        if let Some(key) = api_key {
            config = config.with_api_key(key);
        }

        Self {
            client: Client::with_config(config),
            model: model.into(),
        }
    }

    pub async fn query(
        &self,
        messages: Vec<ChatCompletionRequestMessage>,
        tools: Vec<ChatCompletionTools>,
    ) -> Result<ChatCompletionResponseMessage> {
        let mut req = CreateChatCompletionRequestArgs::default();
        req.model(&self.model).messages(messages);

        if !tools.is_empty() {
            req.tools(tools);
        }

        let response = self.client.chat().create(req.build()?).await?;
        let message = response
            .choices
            .into_iter()
            .next()
            .ok_or_else(|| anyhow::anyhow!("No choices returned from LLM"))?
            .message;

        Ok(message)
    }
}
