use std::{
    io::{self, Write},
    sync::Arc,
};

use anyhow::Result;
use futures::StreamExt;

use crate::{
    client::StreamingChatClient,
    display::{DisplayConfig, DisplayEngine},
    model::{Message, StreamingCompletionRequest},
    streaming::TokenProcessor,
    tool::ToolSet,
    tool_manager::{ConversationHistory, ToolManager},
};

pub struct StreamingSession {
    streaming_client: Arc<dyn StreamingChatClient>,
    tool_manager: ToolManager,
    display_engine: DisplayEngine,
    conversation_history: ConversationHistory,
    model: String,
}

impl StreamingSession {
    pub fn new(
        streaming_client: Arc<dyn StreamingChatClient>,
        tool_set: ToolSet,
        model: String,
        display_config: DisplayConfig,
    ) -> Self {
        let tool_manager = ToolManager::new(tool_set);
        let display_engine = DisplayEngine::new(display_config);
        let conversation_history = ConversationHistory::new(100, 8000); // Max 100 messages or 8k tokens

        Self {
            streaming_client,
            tool_manager,
            display_engine,
            conversation_history,
            model,
        }
    }

    pub fn add_system_prompt(&mut self, prompt: impl ToString) {
        self.conversation_history
            .add_message(Message::system(prompt));
    }

    pub async fn start_streaming_chat(&mut self) -> Result<()> {
        println!("Welcome to streaming chat! Type 'exit' to quit.");

        loop {
            print!("> ");
            io::stdout().flush()?;

            let mut input = String::new();
            io::stdin().read_line(&mut input)?;
            input = input.trim().to_string();

            if input.is_empty() {
                continue;
            }

            if input == "exit" {
                break;
            }

            if let Err(e) = self.process_user_input(input).await {
                self.display_engine.display_error(&e)?;
            }
        }

        Ok(())
    }

    async fn process_user_input(&mut self, input: String) -> Result<()> {
        // Add user message to history
        self.conversation_history.add_message(Message::user(&input));

        // Prepare streaming request
        let messages = self.conversation_history.get_messages();
        let mut request = StreamingCompletionRequest::new(self.model.clone(), messages);

        // Add tools if available
        if self.tool_manager.has_tools() {
            let tools = self.tool_manager.get_available_tools();
            request = request.with_tools(tools);
        }

        // Start streaming response
        self.display_engine.start_response_display()?;

        match self.handle_streaming_response(request).await {
            Ok(final_message) => {
                self.conversation_history.add_message(final_message);
                self.display_engine.finish_response_display()?;
            }
            Err(e) => {
                self.display_engine.display_error(&e)?;
                return Err(e);
            }
        }

        Ok(())
    }

    async fn handle_streaming_response(
        &mut self,
        request: StreamingCompletionRequest,
    ) -> Result<Message> {
        let stream = self.streaming_client.stream_completion(request).await?;
        let mut token_processor = TokenProcessor::new();
        let mut final_content = String::new();

        futures::pin_mut!(stream);

        while let Some(chunk_result) = stream.next().await {
            let chunk = chunk_result?;
            let processing_result = token_processor.process_chunk(chunk);

            // Display tokens in real-time
            for token in &processing_result.tokens_to_display {
                self.display_engine.append_token(token)?;
                final_content.push_str(token);
            }

            // Handle completed tool calls
            if !processing_result.completed_tool_calls.is_empty() {
                let tool_results = self
                    .tool_manager
                    .execute_tool_calls(
                        processing_result.completed_tool_calls,
                        &mut self.display_engine,
                    )
                    .await?;

                // Add tool results to conversation history
                for result_message in tool_results {
                    self.conversation_history.add_message(result_message);
                }

                // Continue streaming with tool results
                let updated_messages = self.conversation_history.get_messages();
                let follow_up_request =
                    StreamingCompletionRequest::new(self.model.clone(), updated_messages);

                // Recursively handle the follow-up streaming response
                let follow_up_stream = self
                    .streaming_client
                    .stream_completion(follow_up_request)
                    .await?;
                futures::pin_mut!(follow_up_stream);

                while let Some(follow_up_chunk) = follow_up_stream.next().await {
                    let chunk = follow_up_chunk?;
                    let result = token_processor.process_chunk(chunk);

                    for token in &result.tokens_to_display {
                        self.display_engine.append_token(token)?;
                        final_content.push_str(token);
                    }

                    if result.is_complete {
                        break;
                    }
                }
            }

            if processing_result.is_complete {
                break;
            }
        }

        Ok(Message::assistant(final_content))
    }
}
