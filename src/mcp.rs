//! O servidor MCP: as ferramentas e o que ele anuncia de si. Nada aqui fecha pedido, de propósito:
//! o checkout cobra de verdade e fica para o app ou o site.

use std::sync::Arc;

use rmcp::handler::server::tool::IntoCallToolResult;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResponse, CallToolResult, ContentBlock, Implementation, JsonObject, ServerCapabilities, ServerConfig};
use rmcp::{ErrorData, ServerHandler, tool, tool_handler, tool_router};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use wreq::Method;

use crate::ifood::{Cliente, Erro, id};

const INSTRUCOES: &str = "Consulta o iFood e monta carrinho. Comece por enderecos (coordenadas da entrega) e buscar ou inicio; o id do \
restaurante serve para restaurante, cardapio e avaliacoes. criar_carrinho, definir_entrega e definir_pagamento mudam o carrinho: use só \
quando o usuário pedir. Este servidor não fecha pedido; o usuário conclui no app ou no site.";

const CONSULTA_RESTAURANTE: &str = "query ($merchantId: String!) { \
merchant(merchantId: $merchantId, required: true) { id name available deliveryTime distance minimumOrderValue priceRange userRating \
mainCategory { code name } deliveryFee { originalValue type value } deliveryMethods { id mode title minTime maxTime value state } paymentCodes } \
merchantExtra(merchantId: $merchantId, required: false) { description userRatingCount shifts { dayOfWeek start duration } \
address { streetName streetNumber district city state zipCode latitude longitude } } }";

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
pub struct EntradaLocal {
    /// latitude da entrega
    #[schemars(range(min = -90, max = 90))]
    latitude: f64,
    /// longitude da entrega
    #[schemars(range(min = -180, max = 180))]
    longitude: f64,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EntradaInicio {
    /// latitude da entrega
    #[schemars(range(min = -90, max = 90))]
    latitude: f64,
    /// longitude da entrega
    #[schemars(range(min = -180, max = 180))]
    longitude: f64,
    /// qual vitrine: HOME_MULTICATEGORY (padrão), HOME_FOOD_DELIVERY_V3 ou HOME_GROCERIES_V3
    vitrine: Option<String>,
    /// quantos cartões (padrão 20, até 50)
    #[schemars(range(min = 1, max = 50))]
    limite: Option<u32>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EntradaPagina {
    /// id da página, vindo de um cartão de inicio
    pagina: String,
    /// latitude da entrega
    #[schemars(range(min = -90, max = 90))]
    latitude: f64,
    /// longitude da entrega
    #[schemars(range(min = -180, max = 180))]
    longitude: f64,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EntradaRestaurante {
    /// id do restaurante, vindo de buscar ou inicio
    restaurante: String,
    /// latitude da entrega (melhora a taxa informada)
    #[schemars(range(min = -90, max = 90))]
    latitude: Option<f64>,
    /// longitude da entrega
    #[schemars(range(min = -180, max = 180))]
    longitude: Option<f64>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EntradaItem {
    /// id do restaurante
    restaurante: String,
    /// id do item, vindo de cardapio
    item: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EntradaSoRestaurante {
    /// id do restaurante
    restaurante: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EntradaAvaliacoes {
    /// id do restaurante
    restaurante: String,
    /// página, a partir de 1 (padrão 1)
    #[schemars(range(min = 1))]
    pagina: Option<u32>,
    /// avaliações por página (padrão 30, até 50)
    #[schemars(range(min = 1, max = 50))]
    limite: Option<u32>,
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

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EntradaPedido {
    /// id do pedido, vindo de pedidos
    pedido: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EntradaRepetir {
    /// id do pedido, vindo de pedidos
    pedido: String,
    /// latitude da entrega
    #[schemars(range(min = -90, max = 90))]
    latitude: Option<f64>,
    /// longitude da entrega
    #[schemars(range(min = -180, max = 180))]
    longitude: Option<f64>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EntradaBeneficios {
    /// latitude da entrega
    #[schemars(range(min = -90, max = 90))]
    latitude: Option<f64>,
    /// longitude da entrega
    #[schemars(range(min = -180, max = 180))]
    longitude: Option<f64>,
    /// raio em km
    raio_km: Option<u32>,
    /// só os cupons deste restaurante (id)
    restaurante: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EntradaCarrinho {
    /// id do restaurante
    restaurante: String,
    /// itens do carrinho
    #[schemars(length(min = 1))]
    itens: Vec<ItemCarrinho>,
    /// o endereço de entrega, como veio de enderecos
    endereco: Option<JsonObject>,
    /// como entregar (padrão do iFood se faltar)
    entrega: Option<Entrega>,
    /// dados da conta, como vieram de perfil
    conta: Option<JsonObject>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ItemCarrinho {
    /// id do item, vindo de cardapio
    id: String,
    #[serde(rename(serialize = "quantity"))]
    #[schemars(range(min = 1))]
    quantidade: u32,
    /// recado para a cozinha
    #[serde(rename(serialize = "observation"), skip_serializing_if = "Option::is_none")]
    observacao: Option<String>,
    /// complementos escolhidos, no formato de item
    #[serde(default, rename(serialize = "subItems"), skip_serializing_if = "Vec::is_empty")]
    complementos: Vec<JsonObject>,
}

// DEFAULT = padrão, PRIORITY = rápida, TAKEOUT = retirar no local.
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "UPPERCASE")]
pub enum Modo {
    Default,
    Priority,
    Takeout,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Entrega {
    /// DEFAULT (padrão), PRIORITY (rápida) ou TAKEOUT (retirar no local)
    #[serde(rename(serialize = "id"))]
    modo: Modo,
    /// entregar agora (padrão true)
    #[serde(default = "sim", rename(serialize = "now"))]
    agora: bool,
}

fn sim() -> bool {
    true
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EntradaEntrega {
    /// id do carrinho, vindo de criar_carrinho
    carrinho: String,
    entrega: Entrega,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EntradaPagamento {
    /// id do carrinho, vindo de criar_carrinho
    carrinho: String,
    /// ids de formas_de_pagamento
    #[schemars(length(min = 1))]
    formas: Vec<String>,
}

#[derive(Clone)]
pub struct Servidor {
    cliente: Arc<Cliente>,
}

type Saida = Result<CallToolResult, Erro>;

// shortcut: devolve o JSON cru, sem outputSchema; tipar quando houver uma resposta real para copiar.
fn ok(v: Value) -> Saida {
    Ok(CallToolResult::success(vec![ContentBlock::text(v.to_string())]))
}

/// A falha do iFood volta como resultado com `isError`, que o modelo lê, e não como erro JSON-RPC.
impl IntoCallToolResult for Erro {
    fn into_call_tool_result(self) -> Result<CallToolResponse, ErrorData> {
        tracing::warn!(erro = ?self, "chamada ao iFood falhou");
        Ok(CallToolResult::error(vec![ContentBlock::text(self.to_string())]).into())
    }
}

fn texto(v: Option<impl ToString>) -> Option<String> {
    v.map(|v| v.to_string())
}

/// Quantos resultados pedir, dentro do que o schema anuncia.
fn limite(v: Option<u32>, padrao: u32) -> Option<String> {
    Some(v.unwrap_or(padrao).clamp(1, 50).to_string())
}

fn ifood() -> Option<String> {
    Some("IFOOD".into())
}

#[tool_router]
impl Servidor {
    pub fn new(cliente: Cliente) -> Self {
        Self { cliente: Arc::new(cliente) }
    }

    #[tool(
        description = "O perfil da conta do iFood (nome, e-mail, telefone).",
        annotations(title = "Perfil", read_only_hint = true, open_world_hint = true)
    )]
    async fn perfil(&self) -> Saida {
        ok(self.cliente.ler("/v1/customers/me", &[]).await?)
    }

    #[tool(
        description = "Os endereços de entrega salvos na conta, com as coordenadas que as outras ferramentas pedem.",
        annotations(title = "Endereços", read_only_hint = true, open_world_hint = true)
    )]
    async fn enderecos(&self) -> Saida {
        ok(self.cliente.ler("/v1/customers/me/addresses", &[]).await?)
    }

    #[tool(
        description = "Os e-mails e telefones verificados da conta.",
        annotations(title = "Contatos", read_only_hint = true, open_world_hint = true)
    )]
    async fn contatos(&self) -> Saida {
        ok(self.cliente.ler("/v1/customers/me/contact-methods", &[]).await?)
    }

    #[tool(
        description = "As formas de login ligadas à conta (e-mail, telefone, Google).",
        annotations(title = "Formas de login", read_only_hint = true, open_world_hint = true)
    )]
    async fn identidades(&self) -> Saida {
        ok(self.cliente.ler("/v1/customers/me/external-identities", &[]).await?)
    }

    #[tool(
        description = "Os cartões de fidelidade da conta.",
        annotations(title = "Fidelidade", read_only_hint = true, open_world_hint = true)
    )]
    async fn fidelidade(&self) -> Saida {
        ok(self.cliente.ler("/v1/customers/me/loyalty-cards", &[]).await?)
    }

    #[tool(
        description = "As formas de pagamento salvas na carteira da conta.",
        annotations(title = "Formas de pagamento", read_only_hint = true, open_world_hint = true)
    )]
    async fn formas_de_pagamento(&self) -> Saida {
        ok(self.cliente.ler("/v1/payments/br/wallet/payment-methods", &[]).await?)
    }

    #[tool(
        description = "Os filtros que a busca do iFood oferece (categoria, preço, restrição alimentar).",
        annotations(title = "Filtros de busca", read_only_hint = true, open_world_hint = true)
    )]
    async fn filtros(&self) -> Saida {
        ok(self.cliente.ler("/v6/filter-options/IFOOD/BR", &[]).await?)
    }

    #[tool(description = "Os pedidos já feitos na conta.", annotations(title = "Pedidos", read_only_hint = true, open_world_hint = true))]
    async fn pedidos(&self, Parameters(e): Parameters<EntradaPedidos>) -> Saida {
        let query = [("page", texto(e.pagina.or(Some(0)))), ("size", limite(e.limite, 10))];
        ok(self.cliente.ler("/v4/customers/me/orders", &query).await?)
    }

    #[tool(
        description = "Um pedido inteiro: itens, valores, pagamento, entrega e andamento.",
        annotations(title = "Pedido", read_only_hint = true, open_world_hint = true)
    )]
    async fn pedido(&self, Parameters(e): Parameters<EntradaPedido>) -> Saida {
        ok(self.cliente.ler(&format!("/v3/customers/me/orders/{}", id(&e.pedido)?), &[]).await?)
    }

    #[tool(
        description = "Os itens de um pedido antigo prontos para criar_carrinho. Só consulta: não cria carrinho nem pedido.",
        annotations(title = "Itens para repetir", read_only_hint = true, open_world_hint = true)
    )]
    async fn repetir_pedido(&self, Parameters(e): Parameters<EntradaRepetir>) -> Saida {
        let query = [("lat", texto(e.latitude)), ("lon", texto(e.longitude))];
        ok(self.cliente.ler(&format!("/v1/customers/me/orders/{}/reorder", id(&e.pedido)?), &query).await?)
    }

    #[tool(
        description = "Os cupons e benefícios da carteira, perto de um local ou de um restaurante.",
        annotations(title = "Cupons e benefícios", read_only_hint = true, open_world_hint = true)
    )]
    async fn beneficios(&self, Parameters(e): Parameters<EntradaBeneficios>) -> Saida {
        let query =
            [("lat", texto(e.latitude)), ("lon", texto(e.longitude)), ("distanceInKm", texto(e.raio_km)), ("merchantId", e.restaurante)];
        ok(self.cliente.ler("/v3/customers/me/wallet/benefits", &query).await?)
    }

    #[tool(
        description = "Busca restaurantes e itens perto de uma coordenada de entrega.",
        annotations(title = "Buscar no iFood", read_only_hint = true, open_world_hint = true)
    )]
    async fn buscar(&self, Parameters(e): Parameters<EntradaBuscar>) -> Saida {
        // Sem declarar os cartões que o cliente entende, a busca volta vazia.
        let corpo = json!({
            "supported-headers": ["OPERATION_HEADER"],
            "supported-cards": ["MERCHANT_LIST", "MERCHANT_LIST_V2", "CATALOG_ITEM_LIST", "CATALOG_ITEM_LIST_V2", "CATALOG_ITEM_LIST_V3"],
            "supported-actions": ["catalog-item", "item-details", "merchant", "search"],
        });
        let query = [
            ("alias", Some("SEARCH_RESULTS_MERCHANT_TAB_GLOBAL".into())),
            ("channel", ifood()),
            ("term", Some(e.termo)),
            ("latitude", texto(Some(e.latitude))),
            ("longitude", texto(Some(e.longitude))),
            ("size", limite(e.limite, 20)),
        ];
        ok(self.cliente.chamar(Method::POST, "/v2/cardstack/search/results", &query, Some(&corpo)).await?)
    }

    #[tool(
        description = "A página inicial do iFood para um local: vitrines, promoções e restaurantes próximos.",
        annotations(title = "Página inicial", read_only_hint = true, open_world_hint = true)
    )]
    async fn inicio(&self, Parameters(e): Parameters<EntradaInicio>) -> Saida {
        let vitrine = e.vitrine.unwrap_or_else(|| "HOME_MULTICATEGORY".into());
        let query = [
            ("alias", Some(vitrine)),
            ("channel", ifood()),
            ("latitude", texto(Some(e.latitude))),
            ("longitude", texto(Some(e.longitude))),
            ("size", limite(e.limite, 20)),
        ];
        ok(self.cliente.ler("/v2/bm/home", &query).await?)
    }

    #[tool(
        description = "Uma página ligada a um cartão de inicio.",
        annotations(title = "Página de vitrine", read_only_hint = true, open_world_hint = true)
    )]
    async fn pagina(&self, Parameters(e): Parameters<EntradaPagina>) -> Saida {
        let query = [("channel", ifood()), ("latitude", texto(Some(e.latitude))), ("longitude", texto(Some(e.longitude)))];
        ok(self.cliente.ler(&format!("/v1/bm/page/{}", id(&e.pagina)?), &query).await?)
    }

    #[tool(
        description = "As categorias disponíveis num local (restaurantes, mercado, farmácia).",
        annotations(title = "Categorias", read_only_hint = true, open_world_hint = true)
    )]
    async fn categorias(&self, Parameters(e): Parameters<EntradaLocal>) -> Saida {
        let query = [("channel", ifood()), ("latitude", texto(Some(e.latitude))), ("longitude", texto(Some(e.longitude)))];
        ok(self.cliente.ler("/v2/categories", &query).await?)
    }

    #[tool(
        description = "Os dados de um restaurante: aberto ou não, taxa, prazo, horários, nota e endereço.",
        annotations(title = "Restaurante", read_only_hint = true, open_world_hint = true)
    )]
    async fn restaurante(&self, Parameters(e): Parameters<EntradaRestaurante>) -> Saida {
        let query = [("channel", ifood()), ("latitude", texto(e.latitude)), ("longitude", texto(e.longitude))];
        let corpo = json!({ "query": CONSULTA_RESTAURANTE, "variables": { "merchantId": id(&e.restaurante)? } });
        ok(self.cliente.chamar(Method::POST, "/v1/merchant-info/graphql", &query, Some(&corpo)).await?)
    }

    #[tool(
        description = "O cardápio de um restaurante, com itens e preços.",
        annotations(title = "Cardápio", read_only_hint = true, open_world_hint = true)
    )]
    async fn cardapio(&self, Parameters(e): Parameters<EntradaRestaurante>) -> Saida {
        let query = [("latitude", texto(e.latitude)), ("longitude", texto(e.longitude))];
        ok(self.cliente.ler(&format!("/v1/merchants/restaurant/{}/catalog", id(&e.restaurante)?), &query).await?)
    }

    #[tool(
        description = "Um item do cardápio com descrição, preço e complementos.",
        annotations(title = "Item do cardápio", read_only_hint = true, open_world_hint = true)
    )]
    async fn item(&self, Parameters(e): Parameters<EntradaItem>) -> Saida {
        let caminho = format!("/v1/merchants/restaurant/{}/items/{}", id(&e.restaurante)?, id(&e.item)?);
        ok(self.cliente.ler(&caminho, &[]).await?)
    }

    #[tool(
        description = "O que a conta já pediu num restaurante.",
        annotations(title = "Itens já pedidos", read_only_hint = true, open_world_hint = true)
    )]
    async fn itens_ja_pedidos(&self, Parameters(e): Parameters<EntradaSoRestaurante>) -> Saida {
        ok(self.cliente.ler(&format!("/v1/customers/me/merchants/{}/items", id(&e.restaurante)?), &[]).await?)
    }

    #[tool(
        description = "As avaliações dos clientes de um restaurante.",
        annotations(title = "Avaliações", read_only_hint = true, open_world_hint = true)
    )]
    async fn avaliacoes(&self, Parameters(e): Parameters<EntradaAvaliacoes>) -> Saida {
        let filtro = json!({
            "restaurantUuid": e.restaurante, "page": e.pagina.unwrap_or(1), "pageSize": e.limite.unwrap_or(30).clamp(1, 50), "visible": true,
        });
        ok(self.cliente.ler("/v1/review/evaluations", &[("filterJson", Some(filtro.to_string()))]).await?)
    }

    #[tool(
        description = "As formas de pagamento que um restaurante aceita.",
        annotations(title = "Pagamentos do restaurante", read_only_hint = true, open_world_hint = true)
    )]
    async fn pagamentos_do_restaurante(&self, Parameters(e): Parameters<EntradaSoRestaurante>) -> Saida {
        let query = [("tags", Some("delivered_by_ifood".into()))];
        ok(self.cliente.ler(&format!("/v1/merchants/{}/payment-methods", id(&e.restaurante)?), &query).await?)
    }

    #[tool(
        description = "Cria um carrinho com itens de um restaurante e devolve o id dele. Não fecha pedido nem cobra.",
        annotations(title = "Criar carrinho", read_only_hint = false, destructive_hint = false, open_world_hint = true)
    )]
    async fn criar_carrinho(&self, Parameters(e): Parameters<EntradaCarrinho>) -> Saida {
        let mut corpo = json!({ "merchant": { "id": e.restaurante }, "items": e.itens });
        if let Some(v) = e.endereco {
            corpo["address"] = v.into();
        }
        if let Some(v) = e.entrega {
            corpo["delivery"] = json!(v);
        }
        if let Some(v) = e.conta {
            corpo["account"] = v.into();
        }
        ok(self.cliente.chamar(Method::POST, "/v1/carts", &[], Some(&corpo)).await?)
    }

    #[tool(
        description = "Troca a forma de entrega de um carrinho.",
        annotations(
            title = "Definir entrega",
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    async fn definir_entrega(&self, Parameters(e): Parameters<EntradaEntrega>) -> Saida {
        let caminho = format!("/v1/carts/{}/deliveryMethod", id(&e.carrinho)?);
        ok(self.cliente.chamar(Method::PUT, &caminho, &[], Some(&json!(e.entrega))).await?)
    }

    #[tool(
        description = "Troca a forma de pagamento de um carrinho. Não cobra.",
        annotations(
            title = "Definir pagamento",
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    async fn definir_pagamento(&self, Parameters(e): Parameters<EntradaPagamento>) -> Saida {
        let caminho = format!("/v1/carts/{}/paymentMethod", id(&e.carrinho)?);
        ok(self.cliente.chamar(Method::PUT, &caminho, &[], Some(&json!(e.formas))).await?)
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
