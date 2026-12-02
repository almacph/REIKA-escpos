use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct StatusResponse {
    pub is_connected: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub print_failure: Option<PrintFailureDetails>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PrintFailurePhase {
    Initialize,
    Command,
    Cut,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct PrintFailureDetails {
    pub print_id: String,
    pub phase: PrintFailurePhase,
    pub completed_commands: usize,
    pub total_commands: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command_index: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    pub content_may_have_printed: bool,
}

impl StatusResponse {
    pub fn success() -> Self {
        StatusResponse {
            is_connected: true,
            error: None,
            print_failure: None,
        }
    }

    pub fn disconnected(error: impl Into<String>) -> Self {
        StatusResponse {
            is_connected: false,
            error: Some(error.into()),
            print_failure: None,
        }
    }

    pub fn error(is_connected: bool, error: impl Into<String>) -> Self {
        StatusResponse {
            is_connected,
            error: Some(error.into()),
            print_failure: None,
        }
    }

    pub fn with_print_failure(mut self, details: PrintFailureDetails) -> Self {
        self.print_failure = Some(details);
        self
    }
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct HealthResponse {
    pub status: &'static str,
    pub version: &'static str,
    pub build_commit: &'static str,
    pub build_dirty: Option<bool>,
    pub uptime_seconds: u64,
}
