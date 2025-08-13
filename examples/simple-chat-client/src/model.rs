use serde::{Deserialize, Serialize};

// Streaming-specific data structures

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Message {
    pub role: String,
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_calls: Option<Vec<ToolCall>>,
}

impl Message {
    pub fn system(content: impl ToString) -> Self {
        Self {
            role: "system".to_string(),
            content: content.to_string(),
            tool_calls: None,
        }
    }

    pub fn user(content: impl ToString) -> Self {
        Self {
            role: "user".to_string(),
            content: content.to_string(),
            tool_calls: None,
        }
    }

    pub fn assistant(content: impl ToString) -> Self {
        Self {
            role: "assistant".to_string(),
            content: content.to_string(),
            tool_calls: None,
        }
    }
}

// Streaming-specific request structure
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct StreamingCompletionRequest {
    pub model: String,
    pub messages: Vec<Message>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tools: Option<Vec<Tool>>,
    pub stream: bool, // Always true for streaming
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stream_options: Option<StreamOptions>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct StreamOptions {
    pub include_usage: bool,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Tool {
    pub name: String,
    pub description: String,
    pub parameters: serde_json::Value,
}

// Streaming response structures
#[derive(Debug, Deserialize)]
pub struct StreamChunk {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub object: Option<String>,
    pub created: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    pub choices: Vec<StreamChoice>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub usage: Option<Usage>,
}

#[derive(Debug, Deserialize)]
pub struct StreamChoice {
    pub index: u32,
    pub delta: MessageDelta,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finish_reason: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct MessageDelta {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_calls: Option<Vec<ToolCallDelta>>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct ToolCallDelta {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub index: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(rename = "type")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub call_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub function: Option<FunctionDelta>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct FunctionDelta {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub arguments: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct Usage {
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
    pub total_tokens: u32,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ToolCall {
    pub id: String,
    #[serde(rename = "type")]
    pub _type: String,
    pub function: ToolFunction,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ToolFunction {
    pub name: String,
    pub arguments: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ToolResult {
    pub success: bool,
    pub contents: Vec<Content>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Content {
    pub content_type: String,
    pub body: String,
}

impl Content {
    pub fn text(content: impl ToString) -> Self {
        Self {
            content_type: "text/plain".to_string(),
            body: content.to_string(),
        }
    }
}

// Helper implementations for streaming types
impl StreamingCompletionRequest {
    pub fn new(model: String, messages: Vec<Message>) -> Self {
        Self {
            model,
            messages,
            temperature: Some(0.7),
            tools: None,
            stream: true,
            stream_options: Some(StreamOptions {
                include_usage: true,
            }),
        }
    }

    pub fn with_tools(mut self, tools: Vec<Tool>) -> Self {
        self.tools = Some(tools);
        self
    }

    pub fn with_temperature(mut self, temperature: f32) -> Self {
        self.temperature = Some(temperature);
        self
    }
}

impl MessageDelta {
    pub fn is_empty(&self) -> bool {
        self.role.is_none() && self.content.is_none() && self.tool_calls.is_none()
    }

    pub fn has_content(&self) -> bool {
        self.content.is_some()
    }

    pub fn has_tool_calls(&self) -> bool {
        self.tool_calls.is_some()
    }
}

impl StreamChunk {
    pub fn is_done(&self) -> bool {
        self.choices
            .iter()
            .any(|choice| choice.finish_reason.is_some())
    }

    pub fn get_content(&self) -> Option<&str> {
        self.choices
            .first()
            .and_then(|choice| choice.delta.content.as_deref())
    }

    pub fn get_tool_calls(&self) -> Option<&Vec<ToolCallDelta>> {
        self.choices
            .first()
            .and_then(|choice| choice.delta.tool_calls.as_ref())
    }
}

#[cfg(test)]
mod tests {
    use serde_json;

    use super::*;

    #[test]
    fn test_streaming_completion_request_creation() {
        let messages = vec![Message::user("Hello")];
        let request = StreamingCompletionRequest::new("gpt-4".to_string(), messages.clone());

        assert_eq!(request.model, "gpt-4");
        assert_eq!(request.messages.len(), 1);
        assert_eq!(request.stream, true);
        assert!(request.stream_options.is_some());
        assert_eq!(request.stream_options.unwrap().include_usage, true);
    }

    #[test]
    fn test_streaming_completion_request_with_tools() {
        let messages = vec![Message::user("Hello")];
        let tools = vec![Tool {
            name: "test_tool".to_string(),
            description: "A test tool".to_string(),
            parameters: serde_json::json!({"type": "object"}),
        }];

        let request = StreamingCompletionRequest::new("gpt-4".to_string(), messages)
            .with_tools(tools.clone())
            .with_temperature(0.5);

        assert!(request.tools.is_some());
        assert_eq!(request.tools.unwrap().len(), 1);
        assert_eq!(request.temperature, Some(0.5));
    }

    #[test]
    fn test_message_delta_helpers() {
        let empty_delta = MessageDelta {
            role: None,
            content: None,
            tool_calls: None,
        };
        assert!(empty_delta.is_empty());
        assert!(!empty_delta.has_content());
        assert!(!empty_delta.has_tool_calls());

        let content_delta = MessageDelta {
            role: Some("assistant".to_string()),
            content: Some("Hello".to_string()),
            tool_calls: None,
        };
        assert!(!content_delta.is_empty());
        assert!(content_delta.has_content());
        assert!(!content_delta.has_tool_calls());

        let tool_delta = MessageDelta {
            role: None,
            content: None,
            tool_calls: Some(vec![ToolCallDelta {
                index: Some(0),
                id: Some("call_123".to_string()),
                call_type: Some("function".to_string()),
                function: Some(FunctionDelta {
                    name: Some("test_function".to_string()),
                    arguments: Some("{}".to_string()),
                }),
            }]),
        };
        assert!(!tool_delta.is_empty());
        assert!(!tool_delta.has_content());
        assert!(tool_delta.has_tool_calls());
    }

    #[test]
    fn test_stream_chunk_helpers() {
        let chunk = StreamChunk {
            id: "chatcmpl-123".to_string(),
            object: Some("chat.completion.chunk".to_string()),
            created: 1234567890,
            model: Some("gpt-4".to_string()),
            choices: vec![StreamChoice {
                index: 0,
                delta: MessageDelta {
                    role: None,
                    content: Some("Hello".to_string()),
                    tool_calls: None,
                },
                finish_reason: None,
            }],
            usage: None,
        };

        assert!(!chunk.is_done());
        assert_eq!(chunk.get_content(), Some("Hello"));
        assert!(chunk.get_tool_calls().is_none());

        let done_chunk = StreamChunk {
            id: "chatcmpl-123".to_string(),
            object: Some("chat.completion.chunk".to_string()),
            created: 1234567890,
            model: Some("gpt-4".to_string()),
            choices: vec![StreamChoice {
                index: 0,
                delta: MessageDelta {
                    role: None,
                    content: None,
                    tool_calls: None,
                },
                finish_reason: Some("stop".to_string()),
            }],
            usage: Some(Usage {
                prompt_tokens: 10,
                completion_tokens: 5,
                total_tokens: 15,
            }),
        };

        assert!(done_chunk.is_done());
        assert!(done_chunk.get_content().is_none());
    }

    #[test]
    fn test_stream_chunk_deserialization() {
        let json_data = r#"{
            "id": "chatcmpl-123",
            "object": "chat.completion.chunk",
            "created": 1234567890,
            "model": "gpt-4",
            "choices": [{
                "index": 0,
                "delta": {
                    "content": "Hello"
                },
                "finish_reason": null
            }]
        }"#;

        let chunk: StreamChunk = serde_json::from_str(json_data).unwrap();
        assert_eq!(chunk.id, "chatcmpl-123");
        assert_eq!(chunk.choices.len(), 1);
        assert_eq!(chunk.get_content(), Some("Hello"));
    }

    #[test]
    fn test_tool_call_delta_deserialization() {
        let json_data = r#"{
            "id": "chatcmpl-123",
            "object": "chat.completion.chunk",
            "created": 1234567890,
            "model": "gpt-4",
            "choices": [{
                "index": 0,
                "delta": {
                    "tool_calls": [{
                        "index": 0,
                        "id": "call_123",
                        "type": "function",
                        "function": {
                            "name": "get_weather",
                            "arguments": "{\"location\": \"NYC\"}"
                        }
                    }]
                },
                "finish_reason": null
            }]
        }"#;

        let chunk: StreamChunk = serde_json::from_str(json_data).unwrap();
        let tool_calls = chunk.get_tool_calls().unwrap();
        assert_eq!(tool_calls.len(), 1);
        assert_eq!(tool_calls[0].id, Some("call_123".to_string()));
        assert_eq!(
            tool_calls[0].function.as_ref().unwrap().name,
            Some("get_weather".to_string())
        );
    }

    #[test]
    fn test_streaming_completion_request_serialization() {
        let messages = vec![Message::user("Hello")];
        let request = StreamingCompletionRequest::new("gpt-4".to_string(), messages);

        let json = serde_json::to_string(&request).unwrap();
        assert!(json.contains("\"stream\":true"));
        assert!(json.contains("\"model\":\"gpt-4\""));

        // Deserialize back to verify round-trip
        let deserialized: StreamingCompletionRequest = serde_json::from_str(&json).unwrap();
        assert_eq!(deserialized.model, "gpt-4");
        assert_eq!(deserialized.stream, true);
    }
}
