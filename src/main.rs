//! mcp-ifood serve o MCP do iFood por stdio. O log vai para stderr: stdout é o protocolo.

use std::process::ExitCode;

use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")))
        .init();
    match mcp_ifood::rodar().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            tracing::error!(erro = format!("{e:#}"), "mcp-ifood parou");
            ExitCode::FAILURE
        }
    }
}
