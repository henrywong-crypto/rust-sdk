use std::time::Duration;

use anyhow::Result;
use tokio::time::timeout;

use crate::{
    display::{DisplayEngine, ToolExecutionStatus},
    model::{Message, ToolCall},
    tool::ToolSet,
};

pub struct ToolManager {
    tool_set: ToolSet,
    execution_timeout: Duration,
}

impl ToolManager {
    pub fn new(tool_set: ToolSet) -> Self {
        Self {
            tool_set,
            execution_timeout: Duration::from_secs(30),
        }
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.execution_timeout = timeout;
        self
    }

    pub async fn execute_tool_calls(
        &self,
        tool_calls: Vec<ToolCall>,
        display: &mut DisplayEngine,
    ) -> Result<Vec<Message>> {
        let mut results = Vec::new();

        for tool_call in tool_calls {
            let tool_name = &tool_call.function.name;

            // Show tool execution starting
            display.show_tool_execution(tool_name, ToolExecutionStatus::Starting)?;

            match self.execute_single_tool_call(&tool_call, display).await {
                Ok(result_message) => {
                    display.show_tool_execution(tool_name, ToolExecutionStatus::Completed)?;
                    results.push(result_message);
                }
                Err(e) => {
                    let error_msg = format!("Tool execution failed: {}", e);
                    display.show_tool_execution(
                        tool_name,
                        ToolExecutionStatus::Failed(error_msg.clone()),
                    )?;

                    // Add error message to conversation
                    results.push(Message::user(format!(
                        "Tool call '{}' failed: {}",
                        tool_name, e
                    )));
                }
            }
        }

        Ok(results)
    }

    async fn execute_single_tool_call(
        &self,
        tool_call: &ToolCall,
        display: &mut DisplayEngine,
    ) -> Result<Message> {
        let tool_name = &tool_call.function.name;

        // Show in progress status
        display.show_tool_execution(tool_name, ToolExecutionStatus::InProgress)?;

        // Get the tool from the tool set
        let tool = self
            .tool_set
            .get_tool(tool_name)
            .ok_or_else(|| anyhow::anyhow!("Tool '{}' not found", tool_name))?;

        // Parse arguments
        let args = serde_json::from_str::<serde_json::Value>(&tool_call.function.arguments)
            .map_err(|e| anyhow::anyhow!("Invalid tool arguments: {}", e))?;

        // Execute tool with timeout
        let result = timeout(self.execution_timeout, tool.call(args))
            .await
            .map_err(|_| {
                anyhow::anyhow!(
                    "Tool execution timed out after {:?}",
                    self.execution_timeout
                )
            })?
            .map_err(|e| anyhow::anyhow!("Tool execution error: {}", e))?;

        // Process tool result
        if result.is_error.unwrap_or(false) {
            return Err(anyhow::anyhow!("Tool returned error"));
        }

        let mut result_content = String::new();
        if let Some(contents) = &result.content {
            for content in contents {
                if let Some(text_content) = content.as_text() {
                    // Try to parse as JSON for pretty printing
                    match serde_json::from_str::<serde_json::Value>(&text_content.text) {
                        Ok(json_value) => {
                            let pretty_json = serde_json::to_string_pretty(&json_value)
                                .unwrap_or_else(|_| text_content.text.clone());
                            result_content.push_str(&pretty_json);
                        }
                        Err(_) => {
                            result_content.push_str(&text_content.text);
                        }
                    }
                    result_content.push('\n');
                }
            }
        }

        if result_content.is_empty() {
            result_content = "Tool executed successfully (no output)".to_string();
        }

        Ok(Message::user(format!(
            "Tool '{}' result: {}",
            tool_name,
            result_content.trim()
        )))
    }

    pub fn get_available_tools(&self) -> Vec<crate::model::Tool> {
        self.tool_set
            .tools()
            .iter()
            .map(|tool| crate::model::Tool {
                name: tool.name(),
                description: tool.description(),
                parameters: tool.parameters(),
            })
            .collect()
    }

    pub fn has_tools(&self) -> bool {
        !self.tool_set.tools().is_empty()
    }
}

// Conversation history management with memory efficiency
pub struct ConversationHistory {
    messages: std::collections::VecDeque<Message>,
    max_messages: usize,
    max_total_tokens: usize,
    current_tokens: usize,
}

impl ConversationHistory {
    pub fn new(max_messages: usize, max_total_tokens: usize) -> Self {
        Self {
            messages: std::collections::VecDeque::new(),
            max_messages,
            max_total_tokens,
            current_tokens: 0,
        }
    }

    pub fn add_message(&mut self, message: Message) {
        let token_count = self.estimate_tokens(&message);

        // Remove old messages if limits would be exceeded
        while (self.messages.len() >= self.max_messages
            || self.current_tokens + token_count > self.max_total_tokens)
            && !self.messages.is_empty()
        {
            if let Some(old_message) = self.messages.pop_front() {
                self.current_tokens = self
                    .current_tokens
                    .saturating_sub(self.estimate_tokens(&old_message));
            }
        }

        self.messages.push_back(message);
        self.current_tokens += token_count;
    }

    pub fn get_messages(&self) -> Vec<Message> {
        self.messages.iter().cloned().collect()
    }

    pub fn clear(&mut self) {
        self.messages.clear();
        self.current_tokens = 0;
    }

    pub fn len(&self) -> usize {
        self.messages.len()
    }

    pub fn is_empty(&self) -> bool {
        self.messages.is_empty()
    }

    // Simple token estimation (rough approximation)
    fn estimate_tokens(&self, message: &Message) -> usize {
        // Rough estimation: 1 token per 4 characters
        (message.content.len() + message.role.len()) / 4 + 10 // +10 for overhead
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_conversation_history() {
        let mut history = ConversationHistory::new(3, 1000);

        assert!(history.is_empty());
        assert_eq!(history.len(), 0);

        history.add_message(Message::user("Hello"));
        history.add_message(Message::assistant("Hi there"));
        history.add_message(Message::user("How are you?"));

        assert_eq!(history.len(), 3);

        // Adding one more should remove the first message
        history.add_message(Message::assistant("I'm doing well"));
        assert_eq!(history.len(), 3);

        let messages = history.get_messages();
        assert_eq!(messages[0].content, "Hi there");
    }

    #[test]
    fn test_tool_manager_creation() {
        let tool_set = ToolSet::default();
        let manager = ToolManager::new(tool_set);

        assert!(!manager.has_tools());
        assert_eq!(manager.get_available_tools().len(), 0);
    }

    #[test]
    fn test_tool_manager_with_timeout() {
        let tool_set = ToolSet::default();
        let manager = ToolManager::new(tool_set).with_timeout(Duration::from_secs(60));

        assert_eq!(manager.execution_timeout, Duration::from_secs(60));
    }
}
