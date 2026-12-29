//! Cliente da API web do iFood. Não é uma API documentada: as rotas e os parâmetros vêm do
//! projeto AriOliv/ifood-mcp (MIT) e ainda não foram confirmados contra o iFood real.

use std::time::Duration;

use serde_json::{Value, json};
use wreq::{Method, RequestBuilder, StatusCode};
use wreq_util::Emulation;

pub const URL: &str = "https://www.ifood.com.br/site-api";

#[derive(Debug, thiserror::Error)]
pub enum Erro {
    #[error(
        "o iFood respondeu com o desafio da Cloudflare (403), que este servidor não resolve. Repetir a chamada não adianta; \
         avise o usuário e sugira usar o site ou o app"
    )]
    Desafio,
    #[error("o iFood recusou a sessão (401): defina IFOOD_ACCESS_TOKEN com um token válido da sua conta e reinicie o servidor")]
    SemSessao,
    #[error("o iFood respondeu status {0}")]
    Status(StatusCode),
    #[error("id {0:?} inválido: use o UUID que veio de buscar")]
    Id(String),
    #[error("falha de rede ou resposta ilegível do iFood")]
    Rede(#[from] wreq::Error),
}

pub struct Cliente {
    base: String,
    token: Option<String>,
    http: wreq::Client,
}

impl Cliente {
    pub fn new(base: &str, token: Option<String>) -> Result<Self, Erro> {
        let http = wreq::Client::builder()
            .emulation(Emulation::Chrome149)
            .cookie_store(true)
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(30))
            .build()?;
        Ok(Self { base: base.to_string(), token, http })
    }

    pub async fn buscar(&self, termo: &str, latitude: f64, longitude: f64, limite: u32) -> Result<Value, Erro> {
        // Sem declarar os cartões que o cliente entende, a busca volta vazia.
        let corpo = json!({
            "supported-headers": ["OPERATION_HEADER"],
            "supported-cards": ["MERCHANT_LIST", "MERCHANT_LIST_V2", "CATALOG_ITEM_LIST", "CATALOG_ITEM_LIST_V2", "CATALOG_ITEM_LIST_V3"],
            "supported-actions": ["catalog-item", "item-details", "merchant", "search"],
        });
        let pedido = self
            .pedido(Method::POST, "/v2/cardstack/search/results")
            .query(&[("alias", "SEARCH_RESULTS_MERCHANT_TAB_GLOBAL"), ("channel", "IFOOD"), ("term", termo)])
            .query(&[("latitude", latitude), ("longitude", longitude)])
            .query(&[("size", limite)])
            .json(&corpo);
        enviar(pedido).await
    }

    pub async fn cardapio(&self, restaurante: &str) -> Result<Value, Erro> {
        // O id entra no caminho da URL: só hexadecimal e hífen, para não alcançar outra rota.
        if restaurante.len() != 36 || !restaurante.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
            return Err(Erro::Id(restaurante.to_string()));
        }
        enviar(self.pedido(Method::GET, &format!("/v1/merchants/restaurant/{restaurante}/catalog"))).await
    }

    pub async fn pedidos(&self, pagina: u32, limite: u32) -> Result<Value, Erro> {
        enviar(self.pedido(Method::GET, "/v4/customers/me/orders").query(&[("page", pagina), ("size", limite)])).await
    }

    fn pedido(&self, metodo: Method, caminho: &str) -> RequestBuilder {
        let r = self.http.request(metodo, format!("{}{caminho}", self.base)).header("accept", "application/json");
        match &self.token {
            Some(t) => r.bearer_auth(t),
            None => r,
        }
    }
}

async fn enviar(pedido: RequestBuilder) -> Result<Value, Erro> {
    let resp = pedido.send().await?;
    if resp.headers().get("cf-mitigated").is_some_and(|v| v == "challenge") {
        return Err(Erro::Desafio);
    }
    match resp.status() {
        StatusCode::UNAUTHORIZED => Err(Erro::SemSessao),
        s if !s.is_success() => Err(Erro::Status(s)),
        _ => Ok(resp.json().await?),
    }
}
