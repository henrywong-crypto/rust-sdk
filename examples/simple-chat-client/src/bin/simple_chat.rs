use std::{process::exit, sync::Arc};

use anyhow::Result;
use clap::{Parser, Subcommand};
use simple_chat_client::{
    chat::StreamingSession,
    client::OpenAIClient,
    config::Config,
    display::DisplayConfig as DisplayEngineConfig,
    tool::{Tool, ToolSet, get_mcp_tools},
};

#[derive(Parser)]
#[command(author, version, about = "Simple Chat Client")]
struct Cli {
    /// Config file path
    #[arg(short, long, value_name = "FILE")]
    config: Option<String>,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Output default config template
    Config,

    /// Start chat
    Chat {
        /// Specify the model name
        #[arg(short, long)]
        model: Option<String>,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Commands::Config => {
            println!("{}", include_str!("../config.toml"));
            return Ok(());
        }
        Commands::Chat { model } => {
            // load config
            let config_path = cli.config;
            let mut config = match config_path {
                Some(path) => Config::load(&path).await?,
                None => {
                    println!("No config file provided, using default config");
                    exit(-1);
                }
            };

            // if command line specify model, override config file setting
            if let Some(model_name) = model {
                config.model_name = Some(model_name);
            }

            // create openai client
            let api_key = config
                .openai_key
                .clone()
                .unwrap_or_else(|| std::env::var("OPENAI_API_KEY").expect("need set api key"));
            let url = config.chat_url.clone();
            println!("use api address: {:?}", url);
            let openai_client = Arc::new(OpenAIClient::new(api_key, url, config.proxy));

            // create tool set
            let mut tool_set = ToolSet::default();

            // load MCP
            if config.mcp.is_some() {
                let mcp_clients = config.create_mcp_clients().await?;

                for (name, client) in mcp_clients.iter() {
                    println!("load MCP tool: {}", name);
                    let server = client.peer().clone();
                    let tools = get_mcp_tools(server).await?;

                    for tool in tools {
                        println!("add tool: {}", tool.name());
                        tool_set.add_tool(tool);
                    }
                }
                tool_set.set_clients(mcp_clients);
            }

            // Simple display config with no indicators
            let display_engine_config = DisplayEngineConfig {
                show_typing_indicator: false,
                tool_execution_symbol: String::new(),
                streaming_symbol: String::new(),
                error_symbol: String::new(),
                update_interval_ms: 50,
            };

            // create streaming session
            let mut session = StreamingSession::new(
                openai_client,
                tool_set,
                config
                    .model_name
                    .unwrap_or_else(|| "gpt-4o-mini".to_string()),
                display_engine_config,
            );

            // add system prompt
            let system_prompt =
                "You are a helpful assistant that can use tools to complete various tasks.";
            session.add_system_prompt(system_prompt);

            // start streaming chat
            session.start_streaming_chat().await?;
        }
    }

    Ok(())
}
