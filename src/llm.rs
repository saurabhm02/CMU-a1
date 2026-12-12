use anyhow::Result;
use async_openai::types::chat::{
    ChatCompletionMessageToolCalls, ChatCompletionRequestAssistantMessageArgs,
    ChatCompletionRequestMessage, ChatCompletionRequestToolMessageArgs,
    ChatCompletionResponseMessage, ChatCompletionTools, CreateChatCompletionRequestArgs,
};
use async_openai::{Client, config::OpenAIConfig};

use crate::tools;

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
        println!("callng llm request: {:?}\n", req);

        let response = self.client.chat().create(req.build()?).await?;
        let message = response
            .choices
            .into_iter()
            .next()
            .ok_or_else(|| anyhow::anyhow!("No choices returned from LLM"))?
            .message;

        Ok(message)
    }

    pub async fn run_agent(
        &self,
        mut messages: Vec<ChatCompletionRequestMessage>,
        tools: Vec<ChatCompletionTools>,
    ) -> Result<String> {
        for i in 0..10 {
            let res = self.query(messages.clone(), tools.clone()).await?;
            println!("this is the {i}th call, and the response is : {:?}\n", res);
            let mut assistant_builder = ChatCompletionRequestAssistantMessageArgs::default();

            if let Some(content) = &res.content {
                assistant_builder.content(content.clone());
            }

            if let Some(tool_calls) = &res.tool_calls {
                assistant_builder.tool_calls(tool_calls.clone());
            }
            messages.push(assistant_builder.build()?.into());

            if let Some(tool_calls) = &res.tool_calls {
                for tc in tool_calls {
                    if let ChatCompletionMessageToolCalls::Function(call) = tc {
                        let output =
                            tools::run_tool(&call.function.name, &call.function.arguments)?;
                        if &call.function.name == "send_message" {
                            return Ok(output);
                        }
                        println!("tool called: {:?} and tool response: {}\n", call, output);

                        let tool_msg: ChatCompletionRequestMessage =
                            ChatCompletionRequestToolMessageArgs::default()
                                .tool_call_id(call.id.clone())
                                .content(output)
                                .build()?
                                .into();
                        messages.push(tool_msg);
                    }
                }
            } else if let Some(content) = res.content {
                return Ok(content);
            }
        }
        Err(anyhow::anyhow!("Step limit reached!!"))
    }
}
