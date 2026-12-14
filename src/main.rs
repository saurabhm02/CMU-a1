use async_openai::types::chat::{
    ChatCompletionRequestMessage, ChatCompletionRequestSystemMessageArgs,
    ChatCompletionRequestUserMessageArgs,
};

use self::llm::LlmClient;
use self::prompts::system::SYSTEM_PROMPT;
use self::tools::chess_tools::{
    play_move, play_move_tool, run_chess_tool, run_python_tool, simulate_move_tool,
};
use crate::tools::tools::{execute_tools, invoke_skill_tool, send_message_tool};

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
    let skills = skills::load_skills(std::path::Path::new("src/skills"))?;
    let mut system_prompt = SYSTEM_PROMPT.to_string();
    if !skills.is_empty() {
        system_prompt.push_str("\n\n Available skills (call `invoke_skill` with the skill name to load full instructions):\n");
        for skill in skills.values() {
            system_prompt.push_str(&format!("{}\n", skill.metadata));
        }
    }
    let sys_msg: ChatCompletionRequestMessage = ChatCompletionRequestSystemMessageArgs::default()
        .content(system_prompt.to_string())
        .build()?
        .into();
    let task = r#"Fix the bug in `./test_chess_app`:

     # Engine crashes after a game-ending human move

     The chess API returns an internal server error when White makes a legal move
     that immediately ends the game. For example, submitting `f7g7` from the
     position below checkmates Black, but `POST /api/move` responds with HTTP 500:

       7k/5Q2/6K1/8/8/8/8/8 w - - 0 1

     A game-ending move should return the final game state normally. The response
     should report that the game is over, identify the result, and contain no engine
     reply. Normal non-terminal moves must continue to receive a deterministic
     engine response.

     Inspect `./test_chess_app`, reproduce the issue, fix it, run the tests, and call `send_message` when done."#;

    let user_msg: ChatCompletionRequestMessage = ChatCompletionRequestUserMessageArgs::default()
        .content(task)
        .build()?
        .into();

    let messages = vec![sys_msg.clone(), user_msg];
    let mut tools = vec![execute_tools()?, send_message_tool()?];
    if !skills.is_empty() {
        tools.push(invoke_skill_tool()?);
    }

    let _is_chess = std::env::args().any(|a| a == "--chess");

    if _is_chess {
        let chess_tools = vec![
            play_move_tool()?,
            simulate_move_tool()?,
            run_python_tool()?,
            invoke_skill_tool()?,
            send_message_tool()?,
        ];

        let chess_task = "Play White on http://127.0.0.1:8000 and win the game. Invoke `select-move` first if available.";
        let chess_user: ChatCompletionRequestMessage =
            ChatCompletionRequestUserMessageArgs::default()
                .content(chess_task)
                .build()?
                .into();

        let ans = llm
            .run_chess_agent(
                vec![sys_msg, chess_user],
                chess_tools,
                &skills,
                "http://127.0.0.1:8000",
            )
            .await?;
        println!("Chess finished:\n{}", ans);
    } else {
        let ans = llm.run_agent(messages, tools, &skills).await?;
        println!("reply from llm: {:?}", ans);
    }

    Ok(())
}
