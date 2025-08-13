use std::{pin::Pin, time::Duration};

use anyhow::Result;
use async_trait::async_trait;
use futures::Stream;
use reqwest::Client as HttpClient;

use crate::{
    model::{StreamChunk, StreamingCompletionRequest},
    streaming::SSEParser,
};

#[async_trait]
pub trait StreamingChatClient: Send + Sync {
    async fn stream_completion(
        &self,
        request: StreamingCompletionRequest,
    ) -> Result<Pin<Box<dyn Stream<Item = Result<StreamChunk>> + Send>>>;
}

pub struct OpenAIClient {
    api_key: String,
    client: HttpClient,
    base_url: String,
}

impl OpenAIClient {
    pub fn new(api_key: String, url: Option<String>, proxy: Option<bool>) -> Self {
        let base_url = url.unwrap_or("https://api.openai.com/v1/chat/completions".to_string());
        let proxy = proxy.unwrap_or(false);
        let client = if proxy {
            HttpClient::new()
        } else {
            HttpClient::builder()
                .no_proxy()
                .build()
                .unwrap_or_else(|_| HttpClient::new())
        };

        Self {
            api_key,
            client,
            base_url,
        }
    }

    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into();
        self
    }
}

#[async_trait]
impl StreamingChatClient for OpenAIClient {
    async fn stream_completion(
        &self,
        request: StreamingCompletionRequest,
    ) -> Result<Pin<Box<dyn Stream<Item = Result<StreamChunk>> + Send>>> {
        let response = self
            .client
            .post(&self.base_url)
            .header("Authorization", format!("Bearer {}", self.api_key))
            .header("Content-Type", "application/json")
            .timeout(Duration::from_secs(60))
            .json(&request)
            .send()
            .await?;

        if !response.status().is_success() {
            let error_text = response.text().await?;
            return Err(anyhow::anyhow!("API Error: {}", error_text));
        }

        // The endpoint IS returning SSE format, so parse it properly
        let stream = self.parse_sse_stream(response).await?;
        Ok(stream)
    }
}

impl OpenAIClient {
    async fn parse_sse_stream(
        &self,
        response: reqwest::Response,
    ) -> Result<Pin<Box<dyn Stream<Item = Result<StreamChunk>> + Send>>> {
        use std::sync::{Arc, Mutex};

        use futures::StreamExt;

        let byte_stream = response.bytes_stream();
        let parser = Arc::new(Mutex::new(SSEParser::new()));

        let stream = byte_stream.filter_map(move |chunk_result| {
            let parser = parser.clone();
            async move {
                match chunk_result {
                    Ok(bytes) => {
                        let mut parser = parser.lock().unwrap();
                        match parser.parse_chunk(&bytes) {
                            Ok(chunks) => {
                                if chunks.is_empty() {
                                    None // No complete chunks yet
                                } else {
                                    // Return the first chunk
                                    Some(Ok(chunks.into_iter().next().unwrap()))
                                }
                            }
                            Err(e) => Some(Err(e)),
                        }
                    }
                    Err(e) => Some(Err(anyhow::anyhow!("Stream error: {}", e))),
                }
            }
        });

        Ok(Box::pin(stream))
    }
}
