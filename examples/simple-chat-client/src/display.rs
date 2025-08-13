use std::{
    collections::HashMap,
    io::{self, Write},
};

#[derive(Debug, Clone)]
pub struct DisplayConfig {
    pub show_typing_indicator: bool,
    pub tool_execution_symbol: String,
    pub streaming_symbol: String,
    pub error_symbol: String,
    pub update_interval_ms: u64,
}

impl Default for DisplayConfig {
    fn default() -> Self {
        Self {
            show_typing_indicator: true,
            tool_execution_symbol: "🔧".to_string(),
            streaming_symbol: "💭".to_string(),
            error_symbol: "❌".to_string(),
            update_interval_ms: 50,
        }
    }
}

#[derive(Debug, Clone)]
pub enum ToolExecutionStatus {
    Starting,
    InProgress,
    Completed,
    Failed(String),
}

pub struct DisplayEngine {
    current_response: String,
    is_streaming: bool,
    tool_execution_status: HashMap<String, ToolExecutionStatus>,
}

impl DisplayEngine {
    pub fn new(_config: DisplayConfig) -> Self {
        Self {
            current_response: String::new(),
            is_streaming: false,
            tool_execution_status: HashMap::new(),
        }
    }

    pub fn start_response_display(&mut self) -> io::Result<()> {
        self.current_response.clear();
        self.is_streaming = true;
        self.tool_execution_status.clear();

        // No indicators - just start streaming directly
        Ok(())
    }

    pub fn append_token(&mut self, token: &str) -> io::Result<()> {
        self.current_response.push_str(token);

        // Just print the new token directly without redrawing everything
        print!("{}", token);
        io::stdout().flush()?;

        Ok(())
    }

    pub fn show_tool_execution(
        &mut self,
        tool_name: &str,
        status: ToolExecutionStatus,
    ) -> io::Result<()> {
        self.tool_execution_status
            .insert(tool_name.to_string(), status.clone());

        // No visual indicators for tool execution - tools run silently
        Ok(())
    }

    pub fn finish_response_display(&mut self) -> io::Result<()> {
        self.is_streaming = false;

        // Just move to next line
        println!();

        Ok(())
    }

    pub fn display_error(&mut self, error: &anyhow::Error) -> io::Result<()> {
        if self.is_streaming {
            println!(); // End current line
        }

        println!("Error: {}", error);
        Ok(())
    }

    pub fn get_current_response(&self) -> &str {
        &self.current_response
    }

    pub fn is_streaming(&self) -> bool {
        self.is_streaming
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_display_config_default() {
        let config = DisplayConfig::default();
        assert!(config.show_typing_indicator);
        assert_eq!(config.tool_execution_symbol, "🔧");
        assert_eq!(config.streaming_symbol, "💭");
        assert_eq!(config.error_symbol, "❌");
    }

    #[test]
    fn test_display_engine_creation() {
        let config = DisplayConfig::default();
        let engine = DisplayEngine::new(config);

        assert!(!engine.is_streaming());
        assert_eq!(engine.get_current_response(), "");
    }
}
