//! O servidor MCP: as ferramentas e o que ele anuncia de si. Só leitura, de propósito: nada aqui
//! monta carrinho nem fecha pedido.

use std::sync::Arc;

use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock, Implementation, ServerCapabilities, ServerConfig};
use rmcp::{ServerHandler, tool, tool_handler, tool_router};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

use crate::ifood::{Cliente, Erro};

const INSTRUCOES: &str = "Consulta o iFood, só leitura: buscar acha restaurantes e itens perto de uma coordenada, cardapio traz o cardápio \
de um restaurante pelo id que veio de buscar, pedidos lista os pedidos da conta. Não faz pedido nem altera a conta.";

// Comentário comum, não de documentação: o schemars o poria no schema como descrição.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EntradaBuscar {
    /// restaurante ou comida, ex. "pizza"
    termo: String,
    /// latitude da entrega, ex. -23.55
    #[schemars(range(min = -90, max = 90))]
    latitude: f64,
    /// longitude da entrega, ex. -46.63
    #[schemars(range(min = -180, max = 180))]
    longitude: f64,
    /// quantos resultados (padrão 20, até 50)
    #[schemars(range(min = 1, max = 50))]
    limite: Option<u32>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EntradaCardapio {
    /// UUID do restaurante, vindo de buscar
    restaurante: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EntradaPedidos {
    /// página, a partir de 0 (padrão 0)
    pagina: Option<u32>,
    /// pedidos por página (padrão 10, até 50)
    #[schemars(range(min = 1, max = 50))]
    limite: Option<u32>,
}

#[derive(Clone)]
pub struct Servidor {
    cliente: Arc<Cliente>,
}

/// A falha do iFood volta como resultado com `isError`, que o modelo lê, e não como erro JSON-RPC.
// shortcut: devolve o JSON cru, sem outputSchema; tipar quando houver uma resposta real para copiar.
fn saida(r: Result<Value, Erro>) -> CallToolResult {
    match r {
        Ok(v) => CallToolResult::success(vec![ContentBlock::text(v.to_string())]),
        Err(e) => {
            tracing::warn!(erro = ?e, "chamada ao iFood falhou");
            CallToolResult::error(vec![ContentBlock::text(e.to_string())])
        }
    }
}

#[tool_router]
impl Servidor {
    pub fn new(cliente: Cliente) -> Self {
        Self { cliente: Arc::new(cliente) }
    }

    #[tool(
        description = "Busca restaurantes e itens no iFood perto de uma coordenada de entrega.",
        annotations(title = "Buscar no iFood", read_only_hint = true, open_world_hint = true)
    )]
    async fn buscar(&self, Parameters(e): Parameters<EntradaBuscar>) -> CallToolResult {
        saida(self.cliente.buscar(&e.termo, e.latitude, e.longitude, e.limite.unwrap_or(20).clamp(1, 50)).await)
    }

    #[tool(
        description = "O cardápio de um restaurante do iFood, com itens e preços.",
        annotations(title = "Cardápio", read_only_hint = true, open_world_hint = true)
    )]
    async fn cardapio(&self, Parameters(e): Parameters<EntradaCardapio>) -> CallToolResult {
        saida(self.cliente.cardapio(&e.restaurante).await)
    }

    #[tool(
        description = "Os pedidos já feitos na conta do iFood. Exige IFOOD_ACCESS_TOKEN no servidor.",
        annotations(title = "Pedidos", read_only_hint = true, open_world_hint = true)
    )]
    async fn pedidos(&self, Parameters(e): Parameters<EntradaPedidos>) -> CallToolResult {
        saida(self.cliente.pedidos(e.pagina.unwrap_or(0), e.limite.unwrap_or(10).clamp(1, 50)).await)
    }
}

#[tool_handler]
impl ServerHandler for Servidor {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new(env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION")).with_title("iFood (não oficial)"))
            .with_instructions(INSTRUCOES)
    }
}
