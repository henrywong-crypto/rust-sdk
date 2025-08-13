use std::{fmt, time::Duration};

use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct McpError {
    pub message: String,
}

impl fmt::Display for McpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for McpError {}

impl McpError {
    pub fn new(message: impl ToString) -> Self {
        Self {
            message: message.to_string(),
        }
    }
}

// Streaming-specific error types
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

    #[error("Network error: {0}")]
    NetworkError(String),

    #[error("JSON parsing error: {0}")]
    JsonError(String),

    #[error("Authentication failed: {0}")]
    AuthenticationFailed(String),
}

impl StreamingError {
    pub fn is_recoverable(&self) -> bool {
        match self {
            StreamingError::ConnectionLost(_) => true,
            StreamingError::RateLimitExceeded => true,
            StreamingError::Timeout(_) => true,
            StreamingError::NetworkError(_) => true,
            StreamingError::InvalidSSEFormat(_) => false, // Skip malformed data
            StreamingError::StreamingNotSupported => false,
            StreamingError::AuthenticationFailed(_) => false,
            StreamingError::ToolExecutionFailed(_) => false,
            StreamingError::JsonError(_) => false,
        }
    }

    pub fn retry_delay(&self) -> Option<Duration> {
        match self {
            StreamingError::ConnectionLost(_) => Some(Duration::from_millis(1000)),
            StreamingError::RateLimitExceeded => Some(Duration::from_millis(5000)),
            StreamingError::Timeout(_) => Some(Duration::from_millis(2000)),
            StreamingError::NetworkError(_) => Some(Duration::from_millis(1500)),
            _ => None,
        }
    }

    pub fn should_skip(&self) -> bool {
        matches!(
            self,
            StreamingError::InvalidSSEFormat(_) | StreamingError::JsonError(_)
        )
    }
}

// Retry manager for handling recoverable errors
pub struct RetryManager {
    max_attempts: u32,
    base_delay: Duration,
    max_delay: Duration,
    backoff_multiplier: f64,
}

impl RetryManager {
    pub fn new(max_attempts: u32, base_delay: Duration) -> Self {
        Self {
            max_attempts,
            base_delay,
            max_delay: Duration::from_secs(30),
            backoff_multiplier: 2.0,
        }
    }

    pub fn with_max_delay(mut self, max_delay: Duration) -> Self {
        self.max_delay = max_delay;
        self
    }

    pub fn with_backoff_multiplier(mut self, multiplier: f64) -> Self {
        self.backoff_multiplier = multiplier;
        self
    }

    pub async fn execute_with_retry<F, T, E>(&self, mut operation: F) -> Result<T, E>
    where
        F: FnMut() -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<T, E>> + Send>>,
        E: Into<StreamingError> + From<StreamingError>,
    {
        let mut attempts = 0;
        let mut delay = self.base_delay;

        loop {
            match operation().await {
                Ok(result) => return Ok(result),
                Err(error) => {
                    let streaming_error: StreamingError = error.into();
                    attempts += 1;

                    // Check if we should skip this error
                    if streaming_error.should_skip() {
                        return Err(streaming_error.into());
                    }

                    // Check if we've exceeded max attempts or error is not recoverable
                    if attempts >= self.max_attempts || !streaming_error.is_recoverable() {
                        return Err(streaming_error.into());
                    }

                    // Use error-specific delay if available, otherwise use exponential backoff
                    let retry_delay = streaming_error.retry_delay().unwrap_or(delay);

                    tokio::time::sleep(retry_delay).await;

                    // Exponential backoff for next attempt
                    delay = std::cmp::min(
                        Duration::from_millis(
                            (delay.as_millis() as f64 * self.backoff_multiplier) as u64,
                        ),
                        self.max_delay,
                    );
                }
            }
        }
    }
}

impl Default for RetryManager {
    fn default() -> Self {
        Self::new(3, Duration::from_millis(1000))
    }
}

// Error recovery strategies
pub struct ErrorRecovery {
    retry_manager: RetryManager,
    skip_malformed_data: bool,
}

impl ErrorRecovery {
    pub fn new() -> Self {
        Self {
            retry_manager: RetryManager::default(),
            skip_malformed_data: true,
        }
    }

    pub fn with_retry_manager(mut self, retry_manager: RetryManager) -> Self {
        self.retry_manager = retry_manager;
        self
    }

    pub fn handle_streaming_error(&self, error: &StreamingError) -> ErrorAction {
        match error {
            StreamingError::InvalidSSEFormat(_) | StreamingError::JsonError(_) => {
                if self.skip_malformed_data {
                    ErrorAction::Skip
                } else {
                    ErrorAction::Fail
                }
            }
            StreamingError::ConnectionLost(_)
            | StreamingError::NetworkError(_)
            | StreamingError::Timeout(_) => ErrorAction::Retry,
            StreamingError::RateLimitExceeded => {
                ErrorAction::RetryWithDelay(Duration::from_secs(5))
            }
            StreamingError::StreamingNotSupported | StreamingError::AuthenticationFailed(_) => {
                ErrorAction::Fail
            }
            StreamingError::ToolExecutionFailed(_) => ErrorAction::Continue,
        }
    }
}

impl Default for ErrorRecovery {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug)]
pub enum ErrorAction {
    Retry,
    RetryWithDelay(Duration),
    Skip,
    Continue,
    Fail,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_streaming_error_recoverability() {
        assert!(StreamingError::ConnectionLost("test".to_string()).is_recoverable());
        assert!(StreamingError::RateLimitExceeded.is_recoverable());
        assert!(!StreamingError::StreamingNotSupported.is_recoverable());
        assert!(!StreamingError::AuthenticationFailed("test".to_string()).is_recoverable());
    }

    #[test]
    fn test_streaming_error_retry_delay() {
        assert_eq!(
            StreamingError::ConnectionLost("test".to_string()).retry_delay(),
            Some(Duration::from_millis(1000))
        );
        assert_eq!(
            StreamingError::RateLimitExceeded.retry_delay(),
            Some(Duration::from_millis(5000))
        );
        assert_eq!(StreamingError::StreamingNotSupported.retry_delay(), None);
    }

    #[test]
    fn test_retry_manager_creation() {
        let manager = RetryManager::new(5, Duration::from_millis(500))
            .with_max_delay(Duration::from_secs(10))
            .with_backoff_multiplier(1.5);

        assert_eq!(manager.max_attempts, 5);
        assert_eq!(manager.base_delay, Duration::from_millis(500));
        assert_eq!(manager.max_delay, Duration::from_secs(10));
        assert_eq!(manager.backoff_multiplier, 1.5);
    }

    #[test]
    fn test_error_recovery_actions() {
        let recovery = ErrorRecovery::new();

        match recovery.handle_streaming_error(&StreamingError::InvalidSSEFormat("test".to_string()))
        {
            ErrorAction::Skip => (),
            _ => panic!("Expected Skip action for invalid SSE format"),
        }

        match recovery.handle_streaming_error(&StreamingError::ConnectionLost("test".to_string())) {
            ErrorAction::Retry => (),
            _ => panic!("Expected Retry action for connection lost"),
        }

        match recovery.handle_streaming_error(&StreamingError::StreamingNotSupported) {
            ErrorAction::Fail => (),
            _ => panic!("Expected Fail action for unsupported streaming"),
        }
    }
}
