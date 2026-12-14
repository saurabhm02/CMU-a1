use anyhow::Result;
use async_openai::types::chat::{ChatCompletionTool, ChatCompletionTools, FunctionObjectArgs};
use reqwest::Client;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::process::Command;

use crate::skills::Skill;

pub async fn play_move(server_url: &str, uci_move: &str) -> Result<String> {
    let client = Client::new();
    let url = format!("{}/api/move", server_url.trim_end_matches('/'));

    let res = client
        .post(&url)
        .json(&json!({"move": uci_move}))
        .send()
        .await?;

    let status = res.status();
    let body = res.text().await?;
    Ok(format!("HTTP {}\n{}", status.as_u16(), body))
}

pub async fn simulate_move(server_url: &str, uci_move: &str) -> Result<String> {
    let client = Client::new();
    let url = format!("{}/api/state", server_url.trim_end_matches('/'));

    let res: Value = client.get(&url).send().await?.json().await?;

    let fen = res["fen"].as_str().unwrap_or("");

    let code = format!(
        r#"import chess, json
board = chess.Board({fen:?})
move = chess.Move.from_uci({uci_move:?})
if move not in board.legal_moves:
    print(json.dumps({{"legal": False, "error": "Illegal move"}}))
else:
    board.push(move)
    outcome = board.outcome(claim_draw=True)
    print(json.dumps({{"legal": True, "fen": board.fen(), "in_check": board.is_check(), "game_over": outcome is not None}}))"#
    );
    run_python(&code)
}

pub fn run_python(code: &str) -> Result<String> {
    let python_bin = if std::path::Path::new("./test_chess_app/.venv/bin/python").exists() {
        "./test_chess_app/.venv/bin/python"
    } else {
        "python3"
    };

    let output = Command::new(python_bin).args(["-c", code]).output()?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);

    Ok(format!(
        "exit_code: {}\nstdout: {}\n stderr: {}",
        output.status.code().unwrap_or(-1),
        stdout,
        stderr
    ))
}

pub async fn run_chess_tool(
    name: &str,
    args_json: &str,
    server_url: &str,
    skills: &HashMap<String, Skill>,
) -> Result<String> {
    let arg: Value = match serde_json::from_str(args_json) {
        Ok(v) => v,
        Err(e) => return Ok(format!("Invalid Json args: {}", e)),
    };

    match name {
        "play_move" => {
            let mv = arg["move"].as_str().unwrap_or("");
            play_move(server_url, mv).await
        }
        "simulate_move" => {
            let mv = arg["move"].as_str().unwrap_or("");
            simulate_move(server_url, mv).await
        }
        "run_python" => {
            let code = arg["code"].as_str().unwrap_or("");
            run_python(code)
        }
        "invoke_skill" => {
            let name = arg["name"].as_str().unwrap_or("");
            match skills.get(name) {
                Some(skill) => Ok(skill.content.clone()),
                None => Ok(format!("Unknown skill: {}", name)),
            }
        }
        "send_message" => {
            let msg = arg["message"].as_str().unwrap_or("");
            println!("Final message:\n{}", msg);
            Ok(msg.to_string())
        }
        _ => Ok(format!("Unkown tool: {}", name)),
    }
}

pub fn play_move_tool() -> Result<ChatCompletionTools> {
    let function = FunctionObjectArgs::default()
        .name("play_move")
        .description("Play a chess move on this live board using UCI notaion (for example e2e4)")
        .parameters(json!({
            "type": "object",
            "properties": {
                "move": {
                    "type": "string",
                    "description": "The move in UCI notation, for example e2e4",
                }
            },
            "required": ["move"],
            "additionalProperties": false,
        }))
        .build()?;
    Ok(ChatCompletionTools::Function(ChatCompletionTool {
        function,
    }))
}

pub fn simulate_move_tool() -> Result<ChatCompletionTools> {
    let function = FunctionObjectArgs::default()
        .name("simulate_move")
        .description(
            "Simulate a chess move without committing it, using UCI notation (for example e2e4)",
        )
        .parameters(json!({
            "type": "object",
            "properties": {
                "move": {
                    "type":"string",
                    "description": "The move in UCI notation, for example e2e4",
                }
            },
            "required": ["move"],
            "additionalProperties": false,
        }))
        .build()?;
    Ok(ChatCompletionTools::Function(ChatCompletionTool {
        function,
    }))
}

pub fn run_python_tool() -> Result<ChatCompletionTools> {
    let function = FunctionObjectArgs::default()
        .name("run_python")
        .description(
            "Run a Python snippet (with python-chess available) to analyze the current position.",
        )
        .parameters(json!({
            "type": "object",
            "properties": {
                "code": {
                    "type": "string",
                    "description": "Python code to execute",
                }
            },
            "required": ["code"],
            "additionalProperties": false,
        }))
        .build()?;
    Ok(ChatCompletionTools::Function(ChatCompletionTool {
        function,
    }))
}
