//! O MCP do iFood por stdio, só leitura. O binário só chama [`rodar`]; a biblioteca existe para
//! os testes de integração.
//!
//! Variável de ambiente: `IFOOD_ACCESS_TOKEN`, o token da sua própria sessão no iFood (opcional;
//! sem ele, o que exige conta responde com erro acionável).

pub mod ifood;
pub mod mcp;

use anyhow::Context;
use rmcp::ServiceExt;

/// Lê o ambiente, monta o servidor e serve até o cliente fechar o stdin.
pub async fn rodar() -> anyhow::Result<()> {
    let token = std::env::var("IFOOD_ACCESS_TOKEN").ok().filter(|t| !t.is_empty());
    let cliente = ifood::Cliente::new(ifood::URL, token).context("montar o cliente HTTP")?;
    let servico = mcp::Servidor::new(cliente).serve(rmcp::transport::stdio()).await.context("iniciar a sessão MCP")?;
    servico.waiting().await.context("sessão MCP")?;
    Ok(())
}
