use async_openai::types::chat::{
    ChatCompletionRequestMessage, ChatCompletionRequestSystemMessageArgs,
    ChatCompletionRequestUserMessageArgs,
};

use self::llm::LlmClient;
use self::prompts::system::SYSTEM_PROMPT;
use self::tools::{execute_tools, send_message_tool};

mod llm;
mod prompts;
mod skills;
mod tools;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();
    let api_key = std::env::var("AI_API_KEY").ok();
    let base_url = std::env::var("AI_BASE_URL").ok();
    let model =
        std::env::var("AI_MODEL").unwrap_or_else(|_| "google/gemma-4-31b-it:free".to_string());

    let llm = LlmClient::new(model, base_url, api_key);
    let sys_msg: ChatCompletionRequestMessage = ChatCompletionRequestSystemMessageArgs::default()
        .content(SYSTEM_PROMPT.to_string())
        .build()?
        .into();
    let user_msg: ChatCompletionRequestMessage = ChatCompletionRequestUserMessageArgs::default()
        .content("what is the best place to learn inference engineering? and can can you please save this in a file name inference.txt if this file in not created please create".to_string())
        .build()?
        .into();

    let messages = vec![sys_msg, user_msg];

    let ans = llm
        .run_agent(messages, vec![execute_tools()?, send_message_tool()?])
        .await?;

    println!("reply from llm: {:?}", ans);

    Ok(())
}
