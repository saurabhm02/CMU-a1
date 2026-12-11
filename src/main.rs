use async_openai::types::chat::{
    ChatCompletionRequestMessage, ChatCompletionRequestSystemMessage,
    ChatCompletionRequestSystemMessageArgs, ChatCompletionRequestUserMessageArgs,
};

use self::llm::LlmClient;
use self::prompts::system::SYSTEM_PROMPT;

mod llm;
mod prompts;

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
        .content("what is the best place to learn inference engineering?".to_string())
        .build()?
        .into();

    let messages = vec![sys_msg, user_msg];

    let ans = llm.query(messages, vec![]).await?;
    match ans.content {
        Some(val) => println!("{:?}", val),
        None => println!("no response from llm!!"),
    }
    Ok(())
}
