//! Server-region scoping for the HTTP API (`/api/{server}/...`). Only `jp` is configured.

use axum::extract::Request;
use axum::middleware::Next;
use axum::response::Response;

use crate::error::{AppError, AppResult};

/// The only configured game server region.
pub const JP: &str = "jp";

/// Validates that a path segment names a configured server region.
pub fn resolve_server(server: &str) -> AppResult<()> {
    if server.eq_ignore_ascii_case(JP) {
        Ok(())
    } else {
        Err(AppError::BadRequest(format!(
            "unsupported server \"{server}\", only \"{JP}\" is configured"
        )))
    }
}

/// Validates the leading path segment (after stripping the API prefix) as a server region.
pub async fn validate_server(request: Request, next: Next) -> AppResult<Response> {
    let path = request.uri().path();
    let server = path.split('/').find(|s| !s.is_empty()).unwrap_or_default();
    resolve_server(server)?;
    Ok(next.run(request).await)
}
