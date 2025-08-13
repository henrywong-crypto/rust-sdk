use std::collections::HashMap;

use anyhow::Result;

use crate::model::{StreamChunk, ToolCall, ToolCallDelta, ToolFunction};

/// SSE Parser for handling Server-Sent Events
pub struct SSEParser {
    buffer: String,
}

impl SSEParser {
    pub fn new() -> Self {
        Self {
            buffer: String::new(),
        }
    }

    pub fn parse_chunk(&mut self, data: &[u8]) -> Result<Vec<StreamChunk>> {
        let text = String::from_utf8_lossy(data);
        self.buffer.push_str(&text);

        let mut chunks = Vec::new();
        let buffer_clone = self.buffer.clone();
        let lines: Vec<&str> = buffer_clone.split('\n').collect();

        // Keep the last incomplete line in buffer
        if let Some(last_line) = lines.last() {
            if !last_line.is_empty() && !text.ends_with('\n') {
                self.buffer = last_line.to_string();
            } else {
                self.buffer.clear();
            }
        }

        // Process complete lines
        let complete_lines = if self.buffer.is_empty() {
            &lines[..]
        } else {
            &lines[..lines.len() - 1]
        };

        for line in complete_lines {
            let line = line.trim();
            if line.starts_with("data: ") {
                let data_content = &line[6..]; // Remove "data: " prefix

                if data_content == "[DONE]" {
                    // End of stream marker
                    continue;
                }

                // Try to parse this data line as a StreamChunk
                match serde_json::from_str::<StreamChunk>(data_content) {
                    Ok(chunk) => {
                        chunks.push(chunk);
                    }
                    Err(_e) => {
                        // Continue processing other chunks instead of failing
                        // Silently skip malformed chunks
                    }
                }
            }
            // Ignore other SSE fields like "event:", "id:", etc.
        }

        Ok(chunks)
    }
}

/// Tool Call Detector for identifying complete tool calls in streaming deltas
pub struct ToolCallDetector {
    partial_calls: HashMap<u32, PartialToolCall>,
}

#[derive(Debug)]
struct PartialToolCall {
    id: Option<String>,
    function_name: Option<String>,
    arguments: String,
}

impl ToolCallDetector {
    pub fn new() -> Self {
        Self {
            partial_calls: HashMap::new(),
        }
    }

    pub fn process_tool_call_delta(&mut self, delta: ToolCallDelta) -> Vec<ToolCall> {
        let index = delta.index.unwrap_or(0);

        let partial = self
            .partial_calls
            .entry(index)
            .or_insert_with(|| PartialToolCall {
                id: None,
                function_name: None,
                arguments: String::new(),
            });

        // Update partial tool call with delta information
        if let Some(id) = delta.id {
            partial.id = Some(id);
        }

        if let Some(function) = delta.function {
            if let Some(name) = function.name {
                partial.function_name = Some(name);
            }
            if let Some(args) = function.arguments {
                partial.arguments.push_str(&args);
            }
        }

        // Check if this tool call is complete
        let mut completed = Vec::new();
        if self.is_call_complete(index) {
            if let Some(tool_call) = self.finalize_tool_call(index) {
                completed.push(tool_call);
            }
        }

        completed
    }

    pub fn is_call_complete(&self, index: u32) -> bool {
        if let Some(partial) = self.partial_calls.get(&index) {
            partial.id.is_some()
                && partial.function_name.is_some()
                && !partial.arguments.is_empty()
                && self.is_valid_json(&partial.arguments)
        } else {
            false
        }
    }

    fn finalize_tool_call(&mut self, index: u32) -> Option<ToolCall> {
        if let Some(partial) = self.partial_calls.remove(&index) {
            Some(ToolCall {
                id: partial.id?,
                _type: "function".to_string(),
                function: ToolFunction {
                    name: partial.function_name?,
                    arguments: partial.arguments,
                },
            })
        } else {
            None
        }
    }

    fn is_valid_json(&self, json_str: &str) -> bool {
        serde_json::from_str::<serde_json::Value>(json_str).is_ok()
    }

    pub fn get_all_completed_calls(&mut self) -> Vec<ToolCall> {
        let mut all_completed = Vec::new();
        let indices: Vec<u32> = self.partial_calls.keys().cloned().collect();

        for index in indices {
            if self.is_call_complete(index) {
                if let Some(tool_call) = self.finalize_tool_call(index) {
                    all_completed.push(tool_call);
                }
            }
        }

        all_completed
    }
}

/// Token Processor handles streaming tokens and builds complete messages
pub struct TokenProcessor {
    accumulated_content: String,
    tool_call_detector: ToolCallDetector,
    is_complete: bool,
}

impl TokenProcessor {
    pub fn new() -> Self {
        Self {
            accumulated_content: String::new(),
            tool_call_detector: ToolCallDetector::new(),
            is_complete: false,
        }
    }

    pub fn process_chunk(&mut self, chunk: StreamChunk) -> ProcessingResult {
        let mut tokens_to_display = Vec::new();
        let mut completed_tool_calls = Vec::new();

        for choice in &chunk.choices {
            // Handle content
            if let Some(content) = &choice.delta.content {
                self.accumulated_content.push_str(content);
                tokens_to_display.push(content.clone());
            }

            // Handle tool calls
            if let Some(tool_calls) = &choice.delta.tool_calls {
                for tool_call_delta in tool_calls {
                    let completed = self
                        .tool_call_detector
                        .process_tool_call_delta(tool_call_delta.clone());
                    completed_tool_calls.extend(completed);
                }
            }

            // Check if response is complete
            if choice.finish_reason.is_some() {
                self.is_complete = true;
                // Get any remaining completed tool calls
                let remaining_calls = self.tool_call_detector.get_all_completed_calls();
                completed_tool_calls.extend(remaining_calls);
            }
        }

        ProcessingResult {
            tokens_to_display,
            completed_tool_calls,
            is_complete: self.is_complete,
            error: None,
        }
    }

    pub fn get_accumulated_content(&self) -> &str {
        &self.accumulated_content
    }

    pub fn is_response_complete(&self) -> bool {
        self.is_complete
    }

    pub fn reset(&mut self) {
        self.accumulated_content.clear();
        self.tool_call_detector = ToolCallDetector::new();
        self.is_complete = false;
    }
}

#[derive(Debug)]
pub struct ProcessingResult {
    pub tokens_to_display: Vec<String>,
    pub completed_tool_calls: Vec<ToolCall>,
    pub is_complete: bool,
    pub error: Option<anyhow::Error>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{FunctionDelta, MessageDelta, StreamChoice};

    #[test]
    fn test_sse_parser_basic() {
        let mut parser = SSEParser::new();
        let sse_data = b"data: {\"id\":\"test\",\"created\":123,\"choices\":[{\"index\":0,\"delta\":{\"content\":\"Hello\"},\"finish_reason\":null}]}\n\n";

        let chunks = parser.parse_chunk(sse_data).unwrap();
        assert_eq!(chunks.len(), 1);
        assert_eq!(chunks[0].get_content(), Some("Hello"));
    }

    #[test]
    fn test_tool_call_detector() {
        let mut detector = ToolCallDetector::new();

        // First delta with tool call start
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
        assert!(completed.is_empty());

        // Second delta completing the arguments
        let delta2 = ToolCallDelta {
            index: Some(0),
            id: None,
            call_type: None,
            function: Some(FunctionDelta {
                name: None,
                arguments: Some("\"New York\"}".to_string()),
            }),
        };

        let completed = detector.process_tool_call_delta(delta2);
        assert_eq!(completed.len(), 1);
        assert_eq!(completed[0].function.name, "get_weather");
        assert_eq!(
            completed[0].function.arguments,
            "{\"location\":\"New York\"}"
        );
    }

    #[test]
    fn test_token_processor() {
        let mut processor = TokenProcessor::new();

        let chunk = StreamChunk {
            id: "test".to_string(),
            object: Some("chat.completion.chunk".to_string()),
            created: 123,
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

        let result = processor.process_chunk(chunk);
        assert_eq!(result.tokens_to_display.len(), 1);
        assert_eq!(result.tokens_to_display[0], "Hello");
        assert!(!result.is_complete);
        assert_eq!(processor.get_accumulated_content(), "Hello");
    }
}
