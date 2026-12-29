//! O MCP do iFood por stdio: consulta a conta e o catálogo e monta carrinho, sem fechar pedido. O
//! binário só chama [`rodar`]; a biblioteca existe para os testes de integração.
//!
//! Variáveis de ambiente, todas da sua própria sessão no iFood e opcionais (ver README):
//! `IFOOD_ACCESS_TOKEN`, `IFOOD_ACCOUNT_ID`, `IFOOD_DEVICE_ID`, `IFOOD_SESSION_ID`,
//! `IFOOD_CLIENT_KEY` e, só para o carrinho, `IFOOD_ACCESS_KEY` e `IFOOD_SECRET_KEY`.

pub mod ifood;
pub mod mcp;

use anyhow::Context;
use rmcp::ServiceExt;

/// Lê o ambiente, monta o servidor e serve até o cliente fechar o stdin.
pub async fn rodar() -> anyhow::Result<()> {
    let cliente = ifood::Cliente::new(ifood::URL, |k| std::env::var(k).ok()).context("montar o cliente HTTP")?;
    let servico = mcp::Servidor::new(cliente).serve(rmcp::transport::stdio()).await.context("iniciar a sessão MCP")?;
    servico.waiting().await.context("sessão MCP")?;
    Ok(())
}
