# Design Document

## Overview

The Streaming Chat Support feature transforms the Simple Chat Client into a real-time streaming application that displays AI responses token-by-token as they are generated. This design completely removes non-streaming support and focuses on delivering a seamless streaming experience with integrated tool call handling, robust error recovery, and performance optimization.

## Architecture

### High-Level Architecture

```mermaid
graph TB
    CLI[CLI Interface] --> StreamingSession[Streaming Chat Session]
    StreamingSession --> StreamingClient[Streaming HTTP Client]
    StreamingSession --> ToolManager[Tool Manager]
    StreamingSession --> DisplayEngine[Display Engine]
    
    StreamingClient --> SSEParser[SSE Parser]
    SSEParser --> TokenProcessor[Token Processor]
    TokenProcessor --> DisplayEngine
    TokenProcessor --> ToolDetector[Tool Call Detector]
    
    ToolDetector --> ToolManager
    ToolManager --> MCPClients[MCP Clients]
    
    DisplayEngine --> Terminal[Terminal Output]
    
    subgraph "Streaming Pipeline"
        SSEParser --> DeltaAccumulator[Delta Accumulator]
        DeltaAccumulator --> MessageBuilder[Message Builder]
        MessageBuilder --> TokenProcessor
    end
    
    subgraph "Error Handling"
        StreamingClient --> ErrorHandler[Error Handler]
        ErrorHandler --> RetryManager[Retry Manager]
        RetryManager --> StreamingClient
    end
```

### Component Responsibilities

1. **StreamingClient**: Manages HTTP streaming connections and SSE parsing
2. **TokenProcessor**: Processes streaming tokens and detects tool calls
3. **DisplayEngine**: Handles real-time display updates and visual feedback
4. **ToolManager**: Manages tool execution during streaming
5. **ErrorHandler**: Provides robust error recovery and retry logic

## Components and Interfaces

### StreamingClient

```rust
use futures::Stream;
use std::pin::Pin;

#[async_trait]
pub trait StreamingChatClient: Send + Sync {
    async fn stream_completion(
        &self, 
        request: StreamingCompletionRequest
    ) -> Result<Pin<Box<dyn Stream<Item = Result<StreamChunk>> + Send>>>;
}

pub struct OpenAIStreamingClient {
    api_key: String,
    client: reqwest::Client,
    base_url: String,
    config: StreamingConfig,
}

impl OpenAIStreamingClient {
    pub fn new(api_key: String, config: StreamingConfig) -> Self;
    async fn parse_sse_stream(&self, response: reqwest::Response) -> Result<StreamingResponse>;
}
```

### StreamingSession

```rust
pub struct StreamingSession {
    client: Arc<dyn StreamingChatClient>,
    tool_manager: ToolManager,
    display_engine: DisplayEngine,
    model: String,
    messages: Vec<Message>,
    config: StreamingConfig,
}

impl StreamingSession {
    pub async fn start_streaming_chat(&mut self) -> Result<()>;
    async fn process_user_input(&mut self, input: String) -> Result<()>;
    async fn handle_streaming_response(&mut self, stream: StreamingResponse) -> Result<()>;
    async fn execute_tool_calls(&mut self, tool_calls: Vec<ToolCall>) -> Result<Vec<ToolResult>>;
}
```

### DisplayEngine

```rust
pub struct DisplayEngine {
    current_response: String,
    is_streaming: bool,
    tool_execution_status: HashMap<String, ToolExecutionStatus>,
    config: DisplayConfig,
}

impl DisplayEngine {
    pub fn start_response_display(&mut self);
    pub fn append_token(&mut self, token: &str) -> Result<()>;
    pub fn show_tool_execution(&mut self, tool_name: &str, status: ToolExecutionStatus);
    pub fn finish_response_display(&mut self);
    pub fn display_error(&mut self, error: &StreamingError);
    
    // Private methods for terminal control
    fn update_display(&mut self) -> Result<()>;
    fn clear_current_line(&mut self);
    fn move_cursor_to_start(&mut self);
}

#[derive(Debug, Clone)]
pub enum ToolExecutionStatus {
    Starting,
    InProgress,
    Completed,
    Failed(String),
}
```

### TokenProcessor

```rust
pub struct TokenProcessor {
    delta_accumulator: DeltaAccumulator,
    tool_call_detector: ToolCallDetector,
    message_builder: MessageBuilder,
}

impl TokenProcessor {
    pub fn process_chunk(&mut self, chunk: StreamChunk) -> ProcessingResult;
    pub fn is_response_complete(&self) -> bool;
    pub fn extract_completed_message(&mut self) -> Option<Message>;
    pub fn extract_tool_calls(&mut self) -> Vec<ToolCall>;
}

pub struct ProcessingResult {
    pub tokens_to_display: Vec<String>,
    pub completed_tool_calls: Vec<ToolCall>,
    pub is_complete: bool,
    pub error: Option<StreamingError>,
}
```

## Data Models

### Streaming-Specific Models

```rust
#[derive(Debug, Serialize)]
pub struct StreamingCompletionRequest {
    pub model: String,
    pub messages: Vec<Message>,
    pub temperature: Option<f32>,
    pub tools: Option<Vec<Tool>>,
    pub stream: bool, // Always true
    pub stream_options: Option<StreamOptions>,
}

#[derive(Debug, Serialize)]
pub struct StreamOptions {
    pub include_usage: bool,
}

#[derive(Debug, Deserialize)]
pub struct StreamChunk {
    pub id: String,
    pub object: String,
    pub created: u64,
    pub model: String,
    pub choices: Vec<StreamChoice>,
    pub usage: Option<Usage>,
}

#[derive(Debug, Deserialize)]
pub struct StreamChoice {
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
    #[serde(rename = "type")]
    pub call_type: Option<String>,
    pub function: Option<FunctionDelta>,
}

#[derive(Debug, Deserialize)]
pub struct FunctionDelta {
    pub name: Option<String>,
    pub arguments: Option<String>,
}
```

### Configuration Models

```rust
#[derive(Debug, Clone)]
pub struct StreamingConfig {
    pub buffer_size: usize,
    pub display_update_interval_ms: u64,
    pub connection_timeout_ms: u64,
    pub retry_attempts: u32,
    pub retry_backoff_ms: u64,
    pub tool_execution_timeout_ms: u64,
}

impl Default for StreamingConfig {
    fn default() -> Self {
        Self {
            buffer_size: 1024,
            display_update_interval_ms: 50,
            connection_timeout_ms: 30000,
            retry_attempts: 3,
            retry_backoff_ms: 1000,
            tool_execution_timeout_ms: 30000,
        }
    }
}

#[derive(Debug, Clone)]
pub struct DisplayConfig {
    pub show_typing_indicator: bool,
    pub tool_execution_symbol: String,
    pub streaming_symbol: String,
    pub error_symbol: String,
}
```

## Streaming Implementation Details

### SSE Processing Pipeline

```rust
pub struct SSEParser {
    buffer: String,
    event_buffer: Vec<String>,
}

impl SSEParser {
    pub fn parse_chunk(&mut self, data: &[u8]) -> Result<Vec<StreamChunk>>;
    
    fn parse_event_line(&self, line: &str) -> Option<SSEEvent>;
    fn build_stream_chunk(&self, data: &str) -> Result<StreamChunk>;
}

pub enum SSEEvent {
    Data(String),
    Event(String),
    Id(String),
    Retry(u64),
}
```

### Tool Call Detection and Execution

```rust
pub struct ToolCallDetector {
    partial_calls: HashMap<u32, PartialToolCall>,
    completed_calls: Vec<ToolCall>,
}

impl ToolCallDetector {
    pub fn process_tool_call_delta(&mut self, delta: ToolCallDelta) -> Vec<ToolCall>;
    pub fn is_call_complete(&self, index: u32) -> bool;
    
    fn accumulate_function_arguments(&mut self, index: u32, args_delta: &str);
    fn finalize_tool_call(&mut self, index: u32) -> Option<ToolCall>;
}

#[derive(Debug)]
struct PartialToolCall {
    id: Option<String>,
    function_name: Option<String>,
    arguments: String,
    is_complete: bool,
}
```

### Display Management

```rust
impl DisplayEngine {
    fn render_streaming_response(&mut self) -> Result<()> {
        // Clear current line
        print!("\r\x1b[K");
        
        // Show streaming indicator
        if self.is_streaming {
            print!("{} ", self.config.streaming_symbol);
        }
        
        // Display accumulated response
        print!("{}", self.current_response);
        
        // Show cursor if streaming
        if self.is_streaming {
            print!("▋");
        }
        
        io::stdout().flush()?;
        Ok(())
    }
    
    fn render_tool_execution(&mut self, tool_name: &str, status: &ToolExecutionStatus) -> Result<()> {
        let status_text = match status {
            ToolExecutionStatus::Starting => "Starting...",
            ToolExecutionStatus::InProgress => "In progress...",
            ToolExecutionStatus::Completed => "✓ Completed",
            ToolExecutionStatus::Failed(err) => &format!("✗ Failed: {}", err),
        };
        
        println!("\n{} {} {}", self.config.tool_execution_symbol, tool_name, status_text);
        Ok(())
    }
}
```

## Error Handling

### Error Types and Recovery

```rust
#[derive(Debug, thiserror::Error)]
pub enum StreamingError {
    #[error("Connection lost: {0}")]
    ConnectionLost(String),
    
    #[error("Invalid SSE format: {0}")]
    InvalidSSEFormat(String),
    
    #[error("Tool execution failed: {0}")]
    ToolExecutionFailed(String),
    
    #[error("API rate limit exceeded")]
    RateLimitExceeded,
    
    #[error("Streaming not supported by endpoint")]
    StreamingNotSupported,
    
    #[error("Timeout: {0}")]
    Timeout(String),
}

impl StreamingError {
    pub fn is_recoverable(&self) -> bool {
        match self {
            StreamingError::ConnectionLost(_) => true,
            StreamingError::RateLimitExceeded => true,
            StreamingError::Timeout(_) => true,
            _ => false,
        }
    }
    
    pub fn retry_delay(&self) -> Option<Duration> {
        match self {
            StreamingError::ConnectionLost(_) => Some(Duration::from_millis(1000)),
            StreamingError::RateLimitExceeded => Some(Duration::from_millis(5000)),
            StreamingError::Timeout(_) => Some(Duration::from_millis(2000)),
            _ => None,
        }
    }
}
```

### Retry Logic

```rust
pub struct RetryManager {
    max_attempts: u32,
    base_delay: Duration,
    max_delay: Duration,
}

impl RetryManager {
    pub async fn execute_with_retry<F, T>(&self, operation: F) -> Result<T>
    where
        F: Fn() -> Pin<Box<dyn Future<Output = Result<T>> + Send>>,
    {
        let mut attempts = 0;
        let mut delay = self.base_delay;
        
        loop {
            match operation().await {
                Ok(result) => return Ok(result),
                Err(error) => {
                    attempts += 1;
                    
                    if attempts >= self.max_attempts || !error.is_recoverable() {
                        return Err(error);
                    }
                    
                    tokio::time::sleep(delay).await;
                    delay = std::cmp::min(delay * 2, self.max_delay);
                }
            }
        }
    }
}
```

## Performance Optimizations

### Token Buffering Strategy

```rust
pub struct TokenBuffer {
    buffer: VecDeque<String>,
    max_size: usize,
    flush_interval: Duration,
    last_flush: Instant,
}

impl TokenBuffer {
    pub fn add_token(&mut self, token: String) -> bool {
        self.buffer.push_back(token);
        
        // Flush if buffer is full or interval elapsed
        self.buffer.len() >= self.max_size || 
        self.last_flush.elapsed() >= self.flush_interval
    }
    
    pub fn flush(&mut self) -> Vec<String> {
        let tokens: Vec<String> = self.buffer.drain(..).collect();
        self.last_flush = Instant::now();
        tokens
    }
}
```

### Memory Management

```rust
pub struct ConversationHistory {
    messages: VecDeque<Message>,
    max_messages: usize,
    max_total_tokens: usize,
    current_tokens: usize,
}

impl ConversationHistory {
    pub fn add_message(&mut self, message: Message) {
        let token_count = self.estimate_tokens(&message);
        
        // Remove old messages if limits exceeded
        while (self.messages.len() >= self.max_messages || 
               self.current_tokens + token_count > self.max_total_tokens) &&
               !self.messages.is_empty() {
            if let Some(old_message) = self.messages.pop_front() {
                self.current_tokens -= self.estimate_tokens(&old_message);
            }
        }
        
        self.messages.push_back(message);
        self.current_tokens += token_count;
    }
}
```

## Testing Strategy

### Unit Tests

```rust
#[cfg(test)]
mod tests {
    use super::*;
    
    #[tokio::test]
    async fn test_sse_parsing() {
        let mut parser = SSEParser::new();
        let sse_data = b"data: {\"choices\":[{\"delta\":{\"content\":\"Hello\"}}]}\n\n";
        
        let chunks = parser.parse_chunk(sse_data).unwrap();
        assert_eq!(chunks.len(), 1);
        assert_eq!(chunks[0].choices[0].delta.content, Some("Hello".to_string()));
    }
    
    #[tokio::test]
    async fn test_tool_call_detection() {
        let mut detector = ToolCallDetector::new();
        
        // Simulate partial tool call deltas
        let delta1 = ToolCallDelta {
            index: Some(0),
            id: Some("call_123".to_string()),
            call_type: Some("function".to_string()),
            function: Some(FunctionDelta {
                name: Some("get_weather".to_string()),
                arguments: Some("{\"location\":".to_string()),
            }),
        };
        
        let completed = detector.process_tool_call_delta(delta1);
        assert!(completed.is_empty()); // Not complete yet
        
        let delta2 = ToolCallDelta {
            index: Some(0),
            function: Some(FunctionDelta {
                name: None,
                arguments: Some("\"New York\"}".to_string()),
            }),
            ..Default::default()
        };
        
        let completed = detector.process_tool_call_delta(delta2);
        assert_eq!(completed.len(), 1);
        assert_eq!(completed[0].function.name, "get_weather");
    }
}
```

### Integration Tests

```rust
#[tokio::test]
async fn test_end_to_end_streaming() {
    let mock_server = MockStreamingServer::new()
        .with_response("Hello")
        .with_tool_call("get_weather", r#"{"location": "NYC"}"#)
        .with_response(" world!");
    
    let client = OpenAIStreamingClient::new_with_mock(mock_server);
    let mut session = StreamingSession::new(client, ToolManager::new(), "gpt-4");
    
    // Test streaming with tool calls
    let result = session.process_user_input("What's the weather?".to_string()).await;
    assert!(result.is_ok());
    
    // Verify tool was called and response was streamed
    assert!(session.messages.iter().any(|m| m.content.contains("Hello world!")));
}
```

## Migration from Non-Streaming

### Breaking Changes

1. **Remove CompletionResponse**: Replace with streaming equivalents
2. **Update ChatClient trait**: Replace with StreamingChatClient
3. **Remove stream parameter**: Always stream, no option
4. **Update error handling**: Add streaming-specific errors

### Migration Steps

```rust
// Before (non-streaming)
let response = client.complete(request).await?;
println!("Response: {}", response.choices[0].message.content);

// After (streaming)
let stream = client.stream_completion(request).await?;
let mut display = DisplayEngine::new();

display.start_response_display();
pin_mut!(stream);

while let Some(chunk) = stream.next().await {
    let chunk = chunk?;
    if let Some(content) = chunk.choices[0].delta.content {
        display.append_token(&content)?;
    }
}

display.finish_response_display();
```

This design provides a comprehensive streaming solution that delivers real-time responses while maintaining robust tool integration and error handling capabilities.