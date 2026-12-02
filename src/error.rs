use std::fmt;

use escpos::errors::PrinterError;
use warp::http::StatusCode;

use crate::models::{PrintFailureDetails, StatusResponse};

#[derive(Debug)]
#[allow(dead_code)]
pub enum AppError {
    InvalidInput(String),
    PrinterError(String),
    PrintFailure {
        message: String,
        details: PrintFailureDetails,
    },
    Internal(String),
    Busy(String),
}

impl AppError {
    pub fn status_code(&self) -> StatusCode {
        match self {
            AppError::InvalidInput(_) => StatusCode::BAD_REQUEST,
            AppError::PrinterError(_) | AppError::PrintFailure { .. } | AppError::Internal(_) => {
                StatusCode::INTERNAL_SERVER_ERROR
            }
            AppError::Busy(_) => StatusCode::SERVICE_UNAVAILABLE,
        }
    }

    pub fn to_response(&self, is_connected: bool) -> StatusResponse {
        let response = StatusResponse::error(is_connected, self.to_string());
        match self {
            AppError::PrintFailure { details, .. } => response.with_print_failure(details.clone()),
            _ => response,
        }
    }

    pub(crate) fn map_print_error(error: PrinterError, details: PrintFailureDetails) -> Self {
        match error {
            PrinterError::Input(message) => AppError::InvalidInput(message),
            error => AppError::PrintFailure {
                message: error.to_string(),
                details,
            },
        }
    }

    pub(crate) fn into_printer_error(self) -> PrinterError {
        match self {
            AppError::InvalidInput(message) => PrinterError::Input(message),
            AppError::PrinterError(message) => PrinterError::Io(message),
            AppError::PrintFailure { message, .. } => PrinterError::Io(message),
            AppError::Internal(message) | AppError::Busy(message) => PrinterError::Io(message),
        }
    }
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AppError::InvalidInput(msg) => write!(f, "Invalid input: {}", msg),
            AppError::PrinterError(msg) => write!(f, "Printer error: {}", msg),
            AppError::PrintFailure { message, .. } => write!(f, "Printer error: {}", message),
            AppError::Internal(msg) => write!(f, "Internal error: {}", msg),
            AppError::Busy(msg) => write!(f, "Service busy: {}", msg),
        }
    }
}

impl From<PrinterError> for AppError {
    fn from(e: PrinterError) -> Self {
        match e {
            PrinterError::Input(msg) => AppError::InvalidInput(msg),
            PrinterError::InvalidResponse(msg) => AppError::PrinterError(msg),
            PrinterError::Io(msg) => AppError::PrinterError(msg),
        }
    }
}

impl From<serde_json::Error> for AppError {
    fn from(e: serde_json::Error) -> Self {
        AppError::InvalidInput(e.to_string())
    }
}
