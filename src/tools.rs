use std::collections::HashMap;
use std::fmt::format;
use std::process::Command;

use anyhow::{Ok, Result};
use async_openai::types::chat::{ChatCompletionTool, ChatCompletionTools, FunctionObjectArgs};
use serde_json::{Value, json};

use crate::skills::{self, Skill};

pub fn execute_tools() -> Result<ChatCompletionTools> {
    let function = FunctionObjectArgs::default()
        .name("execute")
        .description("Execute a bash command and return the output stdout/stderror")
        .parameters(json!({
          "type": "object",
          "properties":  {
              "command": {
                  "type": "string",
                  "description": "The bash command to execute"
              }
          },
          "required": ["command"],
          "additionalProperties": false,
        }))
        .build()?;

    Ok(ChatCompletionTools::Function(ChatCompletionTool {
        function,
    }))
}

pub fn send_message_tool() -> Result<ChatCompletionTools> {
    let function = FunctionObjectArgs::default()
        .name("send_message")
        .description("Send a final message to the user when the task is completed")
        .parameters(json!({
            "type": "object",
            "properties": {
                "message": {
                    "type": "string",
                    "description": "The final response or summary to send"
                }
            },
            "required": ["message"],
            "additionalProperties": false,
        }))
        .build()?;

    Ok(ChatCompletionTools::Function(ChatCompletionTool {
        function,
    }))
}

pub fn invoke_skill_tool() -> Result<ChatCompletionTools> {
    let function = FunctionObjectArgs::default()
        .name("invoke_skill")
        .description("Load the Full instructions of an available skill by name")
        .parameters(json!({
            "type": "object",
            "properties": {
                "name": {
                    "type": "string",
                    "description": "The skill's directory name, for example 'submit-task'."
                }
            },
            "required": ["name"],
            "additionalProperties": false,

        }))
        .build()?;

    Ok(ChatCompletionTools::Function(ChatCompletionTool {
        function,
    }))
}

fn execute(cmd: &str) -> Result<String> {
    let output = if cfg!(target_os = "windows") {
        Command::new("cmd").args(["/C", cmd]).output()?
    } else {
        Command::new("sh").args(["-c", cmd]).output()?
    };

    let std_out = String::from_utf8_lossy(&output.stdout);
    let std_err = String::from_utf8_lossy(&output.stderr);

    Ok(format!(
        "exit_code: {}\nstdout: {}\nstderr: {}",
        output.status.code().unwrap_or(-1),
        std_out,
        std_err
    ))
}

pub fn run_tool(name: &str, agrs: &str, skills: &HashMap<String, Skill>) -> Result<String> {
    let arg: Value = match serde_json::from_str(agrs) {
        std::result::Result::Ok(val) => val,
        Err(e) => return Ok(format!("Invalude json arguments: {}", e)),
    };

    match name {
        "execute" => {
            let cmd = arg["command"].as_str().unwrap_or("");
            execute(cmd)
        }

        "send_message" => {
            let data = arg["message"].as_str().unwrap_or("");
            println!("Final Response: {}", data);
            Ok("message sent".to_string())
        }
        "invoke_skill" => {
            let name = arg["name"].as_str().unwrap_or("");
            match skills.get(name) {
                Some(skill) => Ok(skill.content.clone()),
                None => Ok(format!("Unknown skill: {}", name)),
            }
        }
        _ => Ok(format!("Unknown tool: {}", name)),
    }
}
