# Design Document

## Overview

The Simple Chat Client will be redesigned to support streaming-only responses from AI models, providing real-time token-by-token display of responses while maintaining full MCP tool integration capabilities. The design removes non-streaming support entirely and focuses on delivering a seamless streaming experience with proper tool call handling during streaming sessions.

## Architecture

### High-Level Architecture

```mermaid
graph TB
    CLI[CLI Interface] --> ChatSession[Chat Session]
    ChatSession --> StreamingClient[Streaming Chat Client]
    ChatSession --> ToolSet[Tool Set]
    StreamingClient --> OpenAI[OpenAI Streaming API]
    ToolSet --> MCP[MCP Servers]
    
    subgraph "Streaming Flow"
        StreamingClient --> SSEParser[SSE Parser]
        SSEParser --> TokenProcessor[Token Processor]
        TokenProcessor --> Display[Real-time Display]
        TokenProcessor --> ToolDetector[Tool Call Detector]
        ToolDetector --> ToolExecutor[Tool Executor]
        ToolExecutor --> ToolSet
    end
```

### Core Components

1. **Streaming Chat Client**: Handles Server-Sent Events (SSE) from OpenAI API
2. **Token Processor**: Processes streaming tokens and detects tool calls
3. **Tool Call Handler**: Manages tool execution during streaming
4. **Display Manager**: Provides real-time visual feedback
5. **Session Manager**: Maintains conversation state during streaming

## Components and Interfaces

### StreamingChatClient

```rust
#[async_trait]
pub trait StreamingChatClient: Send + Sync {
    async fn stream_completion(&self, request: CompletionRequest) -> Result<StreamingResponse>;
}

pub struct StreamingResponse {
    pub stream: Pin<Box<dyn Stream<Item = Result<StreamChunk>> + Send>>,
}

pub struct StreamChunk {
    pub delta: Option<MessageDelta>,
    pub finish_reason: Option<String>,
    pub tool_calls: Option<Vec<ToolCallDelta>>,
}
```

### Enhanced ChatSession

```rust
pub struct ChatSession {
    client: Arc<dyn StreamingChatClient>,
    tool_set: ToolSet,
    model: String,
    messages: Vec<Message>,
    display_manager: DisplayManager,
}

impl ChatSession {
    pub async fn stream_chat(&mut self, support_tool: bool) -> Result<()>;
    async fn process_streaming_response(&mut self, stream: StreamingResponse) -> Result<()>;
    async fn handle_tool_calls_during_stream(&mut self, tool_calls: Vec<ToolCall>) -> Result<()>;
}
```

### DisplayManager

```rust
pub struct DisplayManager {
    current_line: String,
    is_streaming: bool,
    tool_execution_indicator: bool,
}

impl DisplayManager {
    pub fn start_streaming(&mut self);
    pub fn append_token(&mut self, token: &str);
    pub fn show_tool_execution(&mut self, tool_name: &str);
    pub fn finish_streaming(&mut self);
    pub fn clear_line(&mut self);
}
```

## Data Models

### Streaming-Specific Models

```rust
#[derive(Debug, Deserialize)]
pub struct StreamingCompletionResponse {
    pub id: String,
    pub object: String,
    pub created: u64,
    pub model: String,
    pub choices: Vec<StreamingChoice>,
}

#[derive(Debug, Deserialize)]
pub struct StreamingChoice {
    pub index: u32,
    pub delta: MessageDelta,
    pub finish_reason: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct MessageDelta {
    pub role: Option<String>,
    pub content: Option<String>,
    pub tool_calls: Option<Vec<ToolCallDelta>>,
}

#[derive(Debug, Deserialize)]
pub struct ToolCallDelta {
    pub index: Option<u32>,
    pub id: Option<String>,
    pub function: Option<FunctionDelta>,
}

#[derive(Debug, Deserialize)]
pub struct FunctionDelta {
    pub name: Option<String>,
    pub arguments: Option<String>,
}
```

### Updated CompletionRequest

```rust
#[derive(Debug, Serialize)]
pub struct CompletionRequest {
    pub model: String,
    pub messages: Vec<Message>,
    pub temperature: Option<f32>,
    pub tools: Option<Vec<Tool>>,
    pub stream: bool, // Always true, no longer optional
}
```

## Streaming Implementation Details

### SSE Processing Flow

1. **Connection Establishment**: Open streaming connection to OpenAI API
2. **Event Parsing**: Parse Server-Sent Events line by line
3. **Delta Processing**: Accumulate message deltas into complete messages
4. **Token Display**: Display tokens in real-time as they arrive
5. **Tool Detection**: Detect when tool calls are complete in the stream
6. **Tool Execution**: Pause streaming, execute tools, resume with results

### Tool Call Handling During Streaming

```rust
pub struct StreamingToolCallHandler {
    accumulated_calls: HashMap<u32, PartialToolCall>,
    completed_calls: Vec<ToolCall>,
}

impl StreamingToolCallHandler {
    pub fn process_tool_call_delta(&mut self, delta: ToolCallDelta) -> Option<Vec<ToolCall>>;
    pub fn is_tool_call_complete(&self, index: u32) -> bool;
    pub fn extract_completed_calls(&mut self) -> Vec<ToolCall>;
}
```

### Display Management

The display manager handles:
- Real-time token rendering without line breaks
- Visual indicators for tool execution ("🔧 Executing tool: function_name...")
- Proper cursor management during streaming
- Clean formatting when streaming completes

## Error Handling

### Streaming-Specific Error Scenarios

1. **Connection Interruption**: Graceful reconnection with context preservation
2. **Malformed SSE Data**: Skip invalid chunks and continue processing
3. **Tool Execution Failures**: Display error and continue streaming
4. **API Rate Limiting**: Implement exponential backoff for streaming requests

### Error Recovery Strategies

```rust
pub enum StreamingError {
    ConnectionLost,
    InvalidSSEFormat,
    ToolExecutionFailed(String),
    ApiRateLimit,
}

impl StreamingError {
    pub fn is_recoverable(&self) -> bool;
    pub fn recovery_strategy(&self) -> RecoveryStrategy;
}
```

## Testing Strategy

### Unit Tests

1. **SSE Parser Tests**: Validate parsing of various SSE formats
2. **Token Processor Tests**: Test token accumulation and display logic
3. **Tool Call Detection Tests**: Verify tool call completion detection
4. **Display Manager Tests**: Test real-time display formatting

### Integration Tests

1. **End-to-End Streaming**: Test complete streaming flow with mock API
2. **Tool Integration**: Test tool execution during streaming scenarios
3. **Error Recovery**: Test various failure and recovery scenarios
4. **MCP Integration**: Test streaming with actual MCP servers

### Mock Streaming Server

```rust
pub struct MockStreamingServer {
    responses: Vec<StreamChunk>,
    delay_ms: u64,
}

impl MockStreamingServer {
    pub fn with_tool_calls(tool_calls: Vec<ToolCall>) -> Self;
    pub fn with_error_at_chunk(chunk_index: usize, error: StreamingError) -> Self;
    pub async fn start_stream(&self) -> StreamingResponse;
}
```

## Performance Considerations

### Streaming Optimizations

1. **Buffer Management**: Efficient token buffering to minimize display updates
2. **Memory Usage**: Limit message history to prevent memory growth
3. **Network Efficiency**: Proper connection pooling and keep-alive
4. **Display Throttling**: Limit display updates to maintain responsiveness

### Resource Management

- Connection pooling for HTTP clients
- Bounded channels for streaming data
- Proper cleanup of streaming resources
- Memory-efficient token accumulation

## Security Considerations

1. **API Key Protection**: Secure handling of OpenAI API keys
2. **Tool Execution Safety**: Validate tool calls before execution
3. **Input Sanitization**: Sanitize user input before streaming
4. **Rate Limiting**: Implement client-side rate limiting

## Migration Strategy

### Removing Non-Streaming Support

1. **Remove `stream: Option<bool>`**: Make streaming mandatory
2. **Update ChatClient Trait**: Replace with StreamingChatClient
3. **Remove CompletionResponse**: Replace with streaming equivalents
4. **Update Error Handling**: Add streaming-specific error types

### Backward Compatibility

Since this is a breaking change that removes non-streaming support entirely, the migration will:
- Update all API calls to use streaming
- Provide clear error messages if streaming is not supported
- Update documentation to reflect streaming-only behavior

## Configuration Changes

### Updated Config Structure

```rust
pub struct Config {
    pub openai_key: Option<String>,
    pub chat_url: Option<String>,
    pub mcp: Option<McpConfig>,
    pub model_name: Option<String>,
    pub proxy: Option<bool>,
    pub support_tool: Option<bool>,
    // New streaming-specific options
    pub streaming_buffer_size: Option<usize>,
    pub display_update_interval_ms: Option<u64>,
    pub connection_timeout_ms: Option<u64>,
}
```

This design ensures that the Simple Chat Client provides a seamless streaming experience while maintaining full compatibility with MCP tools and providing robust error handling and recovery mechanisms.