use anyhow::Result;
use async_openai::types::chat::{
    ChatCompletionMessageToolCalls, ChatCompletionRequestAssistantMessageArgs,
    ChatCompletionRequestMessage, ChatCompletionRequestSystemMessageArgs,
    ChatCompletionRequestToolMessageArgs, ChatCompletionRequestUserMessageArgs,
    ChatCompletionResponseMessage, ChatCompletionTools, CreateChatCompletionRequestArgs,
};
use async_openai::{Client, config::OpenAIConfig};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs;
use std::path::Path;

use crate::prompts::compaction::COMPACTION_PROMPT;
use crate::skills::Skill;
use crate::tools::{chess_tools, tools};

pub struct LlmClient {
    client: Client<OpenAIConfig>,
    model: String,
}

#[derive(Default)]
struct Logs {
    prompts: Vec<Value>,
    responses: Vec<Value>,
    compaction: Vec<Value>,
}

impl Logs {
    fn save(&self, path: &str) -> Result<()> {
        if let Some(parent) = Path::new(path).parent() {
            fs::create_dir_all(parent)?;
        }

        let data = json!({
            "prompts": self.prompts,
            "responses": self.responses,
            "compaction": self.compaction,
        });

        fs::write(path, serde_json::to_string_pretty(&data)?)?;

        Ok(())
    }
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

    pub async fn run_agent(
        &self,
        mut messages: Vec<ChatCompletionRequestMessage>,
        tools: Vec<ChatCompletionTools>,
        skills: &HashMap<String, Skill>,
    ) -> Result<String> {
        let mut logs = Logs::default();

        let res: Result<String> = async {
            for i in 0..100 {
                self.compact_context(&mut messages, 12_000, 6, &mut logs)
                    .await?;

                logs.prompts.push(serde_json::to_value(&messages)?);
                let res = self.query(messages.clone(), tools.clone()).await?;
                logs.responses.push(serde_json::to_value(res.clone())?);
                println!("[step {i}]");
                if let Some(content) = &res.content {
                    println!("  assistant: {}", content);
                }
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
                            let output = tools::run_tool(
                                &call.function.name,
                                &call.function.arguments,
                                skills,
                            )?;
                            if &call.function.name == "send_message" {
                                return Ok(output);
                            }
                            let preview: String = output.chars().take(200).collect();
                            println!(
                                "  tool {}({}) -> {}",
                                call.function.name, call.function.arguments, preview
                            );
                            let output = Self::truncate_tool_output(output, 8_000);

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
        .await;
        logs.save("logs/trajectory.json")?;
        res
    }

    fn estimate_tokens(messages: &[ChatCompletionRequestMessage]) -> usize {
        let json_len = serde_json::to_string(messages)
            .map(|s| s.len())
            .unwrap_or(0);
        json_len / 4
    }

    fn truncate_tool_output(text: String, max_chars: usize) -> String {
        let total = text.chars().count();

        if total <= max_chars {
            return text;
        }

        let truncated: String = text.chars().take(max_chars).collect();
        format!(
            "{}\n\n...[truncated {} chars]",
            truncated,
            total - max_chars
        )
    }

    pub async fn compact_context(
        &self,
        messages: &mut Vec<ChatCompletionRequestMessage>,
        threshold: usize,
        recent: usize,
        logs: &mut Logs,
    ) -> Result<bool> {
        if messages.len() <= 2 + recent {
            return Ok(false);
        }

        let est = Self::estimate_tokens(messages);
        if est <= threshold {
            return Ok(false);
        }

        println!(
            "[compaction] estimated {} tokens > {} threshold, compacting...",
            est, threshold
        );

        let mut split_end = messages.len() - recent;
        while split_end > 2 && matches!(messages[split_end], ChatCompletionRequestMessage::Tool(_))
        {
            split_end -= 1;
        }
        if split_end <= 2 {
            return Ok(false);
        }
        let middle = &messages[2..split_end];
        let middle_json = serde_json::to_string_pretty(middle)?;

        let compact_sys: ChatCompletionRequestMessage =
            ChatCompletionRequestSystemMessageArgs::default()
                .content(COMPACTION_PROMPT.to_string())
                .build()?
                .into();

        let compact_user: ChatCompletionRequestMessage =
            ChatCompletionRequestUserMessageArgs::default()
                .content(format!(
                    "Summarise these earlier messages : \n{}",
                    middle_json
                ))
                .build()?
                .into();

        let summary_res = self.query(vec![compact_sys, compact_user], vec![]).await?;
        let content = summary_res
            .content
            .unwrap_or_else(|| "(no summary)".to_string());

        let summary_entry: ChatCompletionRequestMessage =
            ChatCompletionRequestAssistantMessageArgs::default()
                .content(format!("[Compacted earlier content]\n {}", content))
                .build()?
                .into();
        logs.compaction.push(json!({
            "tokens.before": est,
            "split_end": split_end,
            "summary":content
        }));
        messages.splice(2..split_end, [summary_entry]);
        Ok(true)
    }

    pub async fn run_chess_agent(
        &self,
        mut messages: Vec<ChatCompletionRequestMessage>,
        tools: Vec<ChatCompletionTools>,
        skills: &HashMap<String, Skill>,
        server_url: &str,
    ) -> Result<String> {
        let mut logs = Logs::default();

        let res: Result<String> = async {
            for i in 0..100 {
                self.compact_context(&mut messages, 12_000, 6, &mut logs)
                    .await?;

                logs.prompts.push(serde_json::to_value(&messages)?);

                let res = self.query(messages.clone(), tools.clone()).await?;
                logs.responses.push(serde_json::to_value(res.clone())?);

                println!("[[chess] step {i}]");
                if let Some(content) = &res.content {
                    println!("  assistant: {}", content);
                }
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
                            let output = chess_tools::run_chess_tool(
                                &call.function.name,
                                &call.function.arguments,
                                server_url,
                                skills,
                            )
                            .await?;
                            let preview: String = output.chars().take(200).collect();
                            println!(
                                " [chess]  tool {}({}) -> {}",
                                call.function.name, call.function.arguments, preview
                            );
                            if call.function.name == "send_message"
                                || (call.function.name == "play_move"
                                    && output.contains("\"game_over\":true"))
                            {
                                return Ok(output);
                            }

                            let output = Self::truncate_tool_output(output, 8_000);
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

            Err(anyhow::anyhow!("Chess step limit reached!!"))
        }
        .await;
        logs.save("logs/trajectory_chess.json")?;

        res
    }
}
