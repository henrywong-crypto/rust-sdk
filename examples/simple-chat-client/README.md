# Simple Streaming Chat Client

A streaming chat client implementation using the Model Context Protocol (MCP) SDK. This example demonstrates real-time streaming responses with seamless tool integration, providing a modern chat experience with token-by-token display.

## Features

- **Real-time Streaming**: See AI responses appear token-by-token as they are generated
- **Tool Integration**: Seamless MCP tool execution during streaming with visual feedback
- **Error Recovery**: Robust error handling with automatic retry logic
- **Configurable Display**: Customizable visual indicators and update intervals
- **Performance Optimized**: Efficient token buffering and memory management

## Configuration

The client supports comprehensive configuration through TOML files:

```toml
# Basic settings
openai_key = "your-api-key"
chat_url = "https://api.openai.com/v1/chat/completions"
model_name = "gpt-4"
proxy = false
support_tool = true

# Streaming configuration
[streaming]
buffer_size = 1024
display_update_interval_ms = 50
connection_timeout_ms = 30000
retry_attempts = 3
retry_backoff_ms = 1000
tool_execution_timeout_ms = 30000

# Display configuration
[display]
show_typing_indicator = true
tool_execution_symbol = "🔧"
streaming_symbol = "💭"
error_symbol = "❌"

# MCP server configuration
[[mcp.server]]
name = "filesystem"
protocol = "stdio"
command = "npx"
args = ["-y", "@modelcontextprotocol/server-filesystem", "/path/to/directory"]
```

## Usage

After configuring the config file, you can run the streaming chat:

```bash
./simple_chat --help                                                       # show help info
./simple_chat config > config.toml                                         # output default config to file
./simple_chat --config my_config.toml chat                                 # start streaming chat
./simple_chat --config my_config.toml --model gpt-4 chat                   # start with specific model
```

## Streaming Experience

The client provides a rich streaming experience:

- **💭 Streaming Indicator**: Shows when the AI is generating a response
- **🔧 Tool Execution**: Visual feedback when tools are being executed
- **Real-time Display**: Tokens appear immediately as they're received
- **Error Handling**: Clear error messages with recovery options

## Performance Tuning

You can tune the streaming performance through configuration:

- `buffer_size`: Controls token batching (default: 1024)
- `display_update_interval_ms`: How often to update the display (default: 50ms)
- `connection_timeout_ms`: HTTP connection timeout (default: 30s)
- `retry_attempts`: Number of retry attempts for failed requests (default: 3)

## Breaking Changes from Non-Streaming Version

This version removes all non-streaming support:
- All API calls now use streaming mode
- Real-time token display is mandatory
- Tool calls are handled during streaming
- Configuration has been updated with streaming-specific options 

