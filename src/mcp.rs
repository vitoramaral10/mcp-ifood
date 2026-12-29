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
restaurante serve para restaurante, cardapio e avaliacoes. Em mercado, use catalogo_do_mercado e buscar_no_mercado. criar_carrinho, \
adicionar_itens, alterar_item, aplicar_cupom, definir_entrega, definir_pagamento e cadastrar_endereco mudam a conta: use só quando o \
usuário pedir. Este servidor não fecha pedido; o usuário conclui no app ou no site.";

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
pub struct EntradaMercado {
    /// id do mercado, vindo de inicio com a vitrine HOME_GROCERIES_V3
    mercado: String,
    /// latitude da entrega
    #[schemars(range(min = -90, max = 90))]
    latitude: f64,
    /// longitude da entrega
    #[schemars(range(min = -180, max = 180))]
    longitude: f64,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EntradaBuscaMercado {
    /// id do mercado
    mercado: String,
    /// produto, ex. "arroz 5kg"
    termo: String,
    /// latitude da entrega
    #[schemars(range(min = -90, max = 90))]
    latitude: f64,
    /// longitude da entrega
    #[schemars(range(min = -180, max = 180))]
    longitude: f64,
    /// página, a partir de 0 (padrão 0)
    pagina: Option<u32>,
    /// produtos por página (padrão 20, até 50)
    #[schemars(range(min = 1, max = 50))]
    limite: Option<u32>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EntradaEndereco {
    rua: String,
    numero: String,
    bairro: String,
    cidade: String,
    /// sigla, ex. SP
    estado: String,
    /// CEP, só números
    cep: String,
    complemento: Option<String>,
    /// ponto de referência
    referencia: Option<String>,
    #[schemars(range(min = -90, max = 90))]
    latitude: f64,
    #[schemars(range(min = -180, max = 180))]
    longitude: f64,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EntradaCarrinho {
    /// id do restaurante
    restaurante: String,
    /// itens do carrinho
    #[schemars(length(min = 1))]
    itens: Vec<ItemCarrinho>,
    /// o endereço de entrega, como veio de enderecos: {id, coordinates, streetName, streetNumber, neighborhood, city, state, zipCode}
    endereco: JsonObject,
    /// quem pede, com os dados de perfil: {id, name, email, phone: {countryCode, areaCode, number}}
    conta: JsonObject,
    /// DEFAULT (padrão), PRIORITY (rápida) ou TAKEOUT (retirar no local)
    entrega: Option<Modo>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EntradaSoCarrinho {
    /// id do carrinho, vindo de criar_carrinho
    carrinho: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EntradaMaisItens {
    /// id do carrinho
    carrinho: String,
    /// itens a acrescentar
    #[schemars(length(min = 1))]
    itens: Vec<ItemCarrinho>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EntradaAlterarItem {
    /// id do carrinho
    carrinho: String,
    /// a linha inteira como deve ficar: o que faltar aqui sai do item
    item: ItemCarrinho,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EntradaCupom {
    /// id do carrinho
    carrinho: String,
    /// o benefitsToken de beneficios; muda a cada consulta, então consulte logo antes
    token: String,
    /// código digitado; informe este ou campanha, nunca os dois
    codigo: Option<String>,
    /// campaign.id de um cupom da carteira
    campanha: Option<String>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Complemento {
    /// id da opção, de choices[].garnishItens[] em cardapio
    id: String,
    #[serde(rename(serialize = "quantity"))]
    #[schemars(range(min = 1))]
    quantidade: u32,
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
    /// complementos escolhidos
    #[serde(default, rename(serialize = "subItems"))]
    complementos: Vec<Complemento>,
}

#[derive(Clone, Copy, Deserialize, Serialize, JsonSchema, PartialEq)]
#[serde(rename_all = "UPPERCASE")]
pub enum Modo {
    Default,
    Priority,
    Takeout,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EntradaEntrega {
    /// id do carrinho, vindo de criar_carrinho
    carrinho: String,
    /// DEFAULT (padrão), PRIORITY (rápida) ou TAKEOUT (retirar no local)
    entrega: Modo,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EntradaPagamento {
    /// id do carrinho, vindo de criar_carrinho
    carrinho: String,
    /// ids de paymentMethods em ver_carrinho, ou de formas_de_pagamento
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

/// O que o cliente declara saber ler, como o site manda. Sem isto a resposta volta vazia.
fn vitrine() -> Value {
    json!({
        "supported-headers": ["OPERATION_HEADER"],
        "supported-cards": [
            "MERCHANT_LIST", "MERCHANT_LIST_V2", "FEATURED_MERCHANT_LIST", "MERCHANT_CAROUSEL", "SIMPLE_MERCHANT_CAROUSEL",
            "MERCHANT_LIST_WITH_ITEMS_CAROUSEL", "CATALOG_ITEM_LIST", "CATALOG_ITEM_LIST_V2", "CATALOG_ITEM_LIST_V3",
            "CATALOG_ITEM_CAROUSEL", "CATALOG_ITEM_CAROUSEL_V2", "CATALOG_ITEM_CAROUSEL_V3", "NEXT_CONTENT",
        ],
        "supported-actions": ["catalog-item", "item-details", "merchant", "page", "card-content", "search", "groceries", "groceries-details"],
        "supported-filters": [],
        "feed-feature-name": "",
        "faster-overrides": "",
    })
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
        let query = [
            ("alias", Some("SEARCH_RESULTS_MERCHANT_TAB_GLOBAL".into())),
            ("term", Some(e.termo)),
            ("channel", ifood()),
            ("latitude", texto(Some(e.latitude))),
            ("longitude", texto(Some(e.longitude))),
            ("size", limite(e.limite, 20)),
        ];
        ok(self.cliente.chamar(Method::POST, "/v2/cardstack/search/results", &query, Some(&vitrine())).await?)
    }

    #[tool(
        description = "A página inicial do iFood para um local: vitrines, promoções e restaurantes próximos.",
        annotations(title = "Página inicial", read_only_hint = true, open_world_hint = true)
    )]
    async fn inicio(&self, Parameters(e): Parameters<EntradaInicio>) -> Saida {
        let alias = e.vitrine.unwrap_or_else(|| "HOME_MULTICATEGORY".into());
        let query = [
            ("alias", Some(alias)),
            ("channel", ifood()),
            ("latitude", texto(Some(e.latitude))),
            ("longitude", texto(Some(e.longitude))),
            ("size", limite(e.limite, 20)),
        ];
        ok(self.cliente.chamar(Method::POST, "/v2/bm/home", &query, Some(&vitrine())).await?)
    }

    #[tool(
        description = "Uma página ligada a um cartão de inicio.",
        annotations(title = "Página de vitrine", read_only_hint = true, open_world_hint = true)
    )]
    async fn pagina(&self, Parameters(e): Parameters<EntradaPagina>) -> Saida {
        let query = [("channel", ifood()), ("latitude", texto(Some(e.latitude))), ("longitude", texto(Some(e.longitude)))];
        ok(self.cliente.chamar(Method::POST, &format!("/v1/bm/page/{}", id(&e.pagina)?), &query, Some(&vitrine())).await?)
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
        let corpo = json!({
            "merchant": { "id": e.restaurante },
            "address": e.endereco,
            "items": e.itens,
            "delivery": { "id": e.entrega.unwrap_or(Modo::Default), "now": true, "deliveryBy": "IFOOD" },
            "account": e.conta,
            "source": { "name": "web", "platform": "desktop", "requester": "ifood", "parameters": [{ "name": "version", "value": "9.178.5" }] },
        });
        ok(self.cliente.chamar(Method::POST, "/v2/carts", &[], Some(&corpo)).await?)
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
        // "DELIVERY" foi capturado; "TAKEOUT" é dedução.
        let mode = if e.entrega == Modo::Takeout { "TAKEOUT" } else { "DELIVERY" };
        let corpo = json!({ "id": e.entrega, "mode": mode, "now": true, "deliveryBy": "IFOOD" });
        ok(self.cliente.chamar(Method::PUT, &format!("/v2/carts/{}/deliveryMethod", id(&e.carrinho)?), &[], Some(&corpo)).await?)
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
        let corpo: Value = e.formas.iter().map(|f| json!({ "id": f })).collect();
        ok(self.cliente.chamar(Method::PUT, &format!("/v2/carts/{}/paymentMethod", id(&e.carrinho)?), &[], Some(&corpo)).await?)
    }

    #[tool(
        description = "O resumo das conversas da conta com lojas e entregadores.",
        annotations(title = "Conversas", read_only_hint = true, open_world_hint = true)
    )]
    async fn conversas(&self) -> Saida {
        ok(self.cliente.ler("/v1/customers/me/chats/summary", &[]).await?)
    }

    #[tool(
        description = "As preferências de privacidade de dados da conta.",
        annotations(title = "Privacidade", read_only_hint = true, open_world_hint = true)
    )]
    async fn privacidade(&self) -> Saida {
        ok(self.cliente.ler("/v1/customers/me/data-privacy/preferences", &[]).await?)
    }

    #[tool(
        description = "Salva um endereço de entrega novo na conta.",
        annotations(title = "Cadastrar endereço", read_only_hint = false, destructive_hint = false, open_world_hint = true)
    )]
    async fn cadastrar_endereco(&self, Parameters(e): Parameters<EntradaEndereco>) -> Saida {
        let mut corpo = json!({
            "streetName": e.rua, "streetNumber": e.numero, "neighborhood": e.bairro, "city": e.cidade, "state": e.estado, "country": "BR",
            "postalCode": e.cep, "coordinates": { "latitude": e.latitude, "longitude": e.longitude }, "provider": "GOOGLE",
        });
        if let Some(v) = e.complemento {
            corpo["complement"] = v.into();
        }
        if let Some(v) = e.referencia {
            corpo["reference"] = v.into();
        }
        ok(self.cliente.chamar(Method::POST, "/v1/customers/me/addresses", &[], Some(&corpo)).await?)
    }

    #[tool(
        description = "A linha do tempo de um pedido: confirmado, saiu para entrega, entregue.",
        annotations(title = "Acompanhar pedido", read_only_hint = true, open_world_hint = true)
    )]
    async fn acompanhar_pedido(&self, Parameters(e): Parameters<EntradaPedido>) -> Saida {
        ok(self.cliente.ler(&format!("/v1/customers/me/orders/{}/events", id(&e.pedido)?), &[]).await?)
    }

    #[tool(
        description = "Onde está o entregador de um pedido em andamento. Responde 404 quando quem entrega é a própria loja.",
        annotations(title = "Rastrear entrega", read_only_hint = true, open_world_hint = true)
    )]
    async fn rastrear_entrega(&self, Parameters(e): Parameters<EntradaPedido>) -> Saida {
        ok(self.cliente.ler(&format!("/v1/customers/me/orders/{}/tracking", id(&e.pedido)?), &[]).await?)
    }

    #[tool(
        description = "O catálogo de um mercado, por seções. Para achar um produto, prefira buscar_no_mercado.",
        annotations(title = "Catálogo do mercado", read_only_hint = true, open_world_hint = true)
    )]
    async fn catalogo_do_mercado(&self, Parameters(e): Parameters<EntradaMercado>) -> Saida {
        let query = [("latitude", texto(Some(e.latitude))), ("longitude", texto(Some(e.longitude)))];
        ok(self.cliente.ler(&format!("/v1/merchants/multicategory/{}/catalog", id(&e.mercado)?), &query).await?)
    }

    #[tool(
        description = "Busca produtos dentro de um mercado, com preço. O id do produto serve para o carrinho.",
        annotations(title = "Buscar no mercado", read_only_hint = true, open_world_hint = true)
    )]
    async fn buscar_no_mercado(&self, Parameters(e): Parameters<EntradaBuscaMercado>) -> Saida {
        let caminho = format!("/v2/search/merchants/{}/catalog-items", id(&e.mercado)?);
        let query = [
            ("term", Some(e.termo)),
            ("channel", ifood()),
            ("latitude", texto(Some(e.latitude))),
            ("longitude", texto(Some(e.longitude))),
            ("page", texto(e.pagina.or(Some(0)))),
            ("size", limite(e.limite, 20)),
            ("item_from_merchant_ids", Some(e.mercado)),
        ];
        ok(self.cliente.ler(&caminho, &query).await?)
    }

    #[tool(
        description = "As promoções de um mercado.",
        annotations(title = "Promoções do mercado", read_only_hint = true, open_world_hint = true)
    )]
    async fn promocoes(&self, Parameters(e): Parameters<EntradaMercado>) -> Saida {
        let query =
            [("latitude", texto(Some(e.latitude))), ("longitude", texto(Some(e.longitude))), ("accessPoint", Some("GROCERIES".into()))];
        ok(self.cliente.ler(&format!("/v1/merchants/{}/promotions", id(&e.mercado)?), &query).await?)
    }

    #[tool(
        description = "Um carrinho como está: itens, taxas, desconto, total e formas de pagamento.",
        annotations(title = "Ver carrinho", read_only_hint = true, open_world_hint = true)
    )]
    async fn ver_carrinho(&self, Parameters(e): Parameters<EntradaSoCarrinho>) -> Saida {
        ok(self.cliente.ler(&format!("/v2/carts/{}", id(&e.carrinho)?), &[]).await?)
    }

    #[tool(
        description = "Acrescenta itens a um carrinho.",
        annotations(title = "Adicionar itens", read_only_hint = false, destructive_hint = false, open_world_hint = true)
    )]
    async fn adicionar_itens(&self, Parameters(e): Parameters<EntradaMaisItens>) -> Saida {
        ok(self.cliente.chamar(Method::POST, &format!("/v2/carts/{}/items", id(&e.carrinho)?), &[], Some(&json!(e.itens))).await?)
    }

    #[tool(
        description = "Troca a quantidade, os complementos ou o recado de um item do carrinho.",
        annotations(
            title = "Alterar item",
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    async fn alterar_item(&self, Parameters(e): Parameters<EntradaAlterarItem>) -> Saida {
        let caminho = format!("/v2/carts/{}/items/{}", id(&e.carrinho)?, id(&e.item.id)?);
        ok(self.cliente.chamar(Method::PUT, &caminho, &[], Some(&json!(e.item))).await?)
    }

    #[tool(
        description = "Aplica um cupom a um carrinho. Chame beneficios logo antes, para ter um token novo.",
        annotations(
            title = "Aplicar cupom",
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    async fn aplicar_cupom(&self, Parameters(e): Parameters<EntradaCupom>) -> Saida {
        let corpo = match (e.codigo, e.campanha) {
            (Some(c), None) => json!({ "token": e.token, "code": c }),
            (None, Some(c)) => json!({ "token": e.token, "campaignId": c }),
            _ => return Err(Erro::Entrada("informe codigo ou campanha, um dos dois")),
        };
        ok(self.cliente.chamar(Method::PUT, &format!("/v2/carts/{}/voucher", id(&e.carrinho)?), &[], Some(&corpo)).await?)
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
