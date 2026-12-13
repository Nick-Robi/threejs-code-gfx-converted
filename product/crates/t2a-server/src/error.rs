use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Serialize;
use t2a_runtime::ArtifactAccessError;
use t2a_types::T2aError;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ErrorEnvelope {
    error: ErrorBody,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ErrorBody {
    code: &'static str,
    message: String,
}

#[derive(Debug)]
pub struct ApiError {
    pub status: StatusCode,
    pub code: &'static str,
    pub message: String,
}

impl ApiError {
    pub fn bad_request(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::BAD_REQUEST,
            code: "BAD_REQUEST",
            message: message.into(),
        }
    }

    pub fn forbidden(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::FORBIDDEN,
            code: "FORBIDDEN",
            message: message.into(),
        }
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::NOT_FOUND,
            code: "NOT_FOUND",
            message: message.into(),
        }
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::INTERNAL_SERVER_ERROR,
            code: "INTERNAL_ERROR",
            message: message.into(),
        }
    }
}

impl From<ArtifactAccessError> for ApiError {
    fn from(err: ArtifactAccessError) -> Self {
        match err {
            ArtifactAccessError::Forbidden(msg) => Self::forbidden(msg),
            ArtifactAccessError::NotFound(msg) => Self::not_found(msg),
            ArtifactAccessError::Io(io) => Self::internal(io.to_string()),
        }
    }
}

impl From<T2aError> for ApiError {
    fn from(err: T2aError) -> Self {
        match err {
            T2aError::Validation(msg) | T2aError::Transpile(msg) => Self::bad_request(msg),
            T2aError::NotFound(msg) => Self::not_found(msg),
            T2aError::Storage(msg) if msg.starts_with("FORBIDDEN:") => Self::forbidden(msg),
            T2aError::Cancelled(msg) => Self {
                status: StatusCode::CONFLICT,
                code: "CANCELLED",
                message: msg,
            },
            other => Self::internal(other.to_string()),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let body = ErrorEnvelope {
            error: ErrorBody {
                code: self.code,
                message: self.message,
            },
        };
        (self.status, Json(body)).into_response()
    }
}
