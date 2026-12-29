//! Cliente da API web do iFood. Não é uma API documentada: as rotas e os parâmetros vêm do
//! projeto AriOliv/ifood-mcp (MIT) e ainda não foram confirmados contra o iFood real.

use std::time::Duration;

use anyhow::Context;
use serde_json::Value;
use wreq::header::{HeaderMap, HeaderName, HeaderValue};
use wreq::{Method, StatusCode};
use wreq_util::Emulation;

pub const URL: &str = "https://www.ifood.com.br/site-api";

/// Cabeçalhos da sessão e a variável de onde cada um sai.
const SESSAO: [(&str, &str); 5] = [
    ("account_id", "IFOOD_ACCOUNT_ID"),
    ("x-ifood-user-id", "IFOOD_ACCOUNT_ID"),
    ("x-ifood-device-id", "IFOOD_DEVICE_ID"),
    ("x-ifood-session-id", "IFOOD_SESSION_ID"),
    ("x-client-application-key", "IFOOD_CLIENT_KEY"),
];
/// Só as rotas de carrinho levam estes.
const CARRINHO: [(&str, &str); 2] = [("access_key", "IFOOD_ACCESS_KEY"), ("secret_key", "IFOOD_SECRET_KEY")];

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
    #[error("id {0:?} inválido: use o id exatamente como veio de outra ferramenta")]
    Id(String),
    #[error("falha de rede no contato com o iFood")]
    Rede(#[from] wreq::Error),
    #[error("resposta ilegível do iFood")]
    Corpo(#[from] serde_json::Error),
}

/// Um parâmetro de query; `None` fica fora da URL.
pub type Par = (&'static str, Option<String>);

pub struct Cliente {
    base: String,
    http: wreq::Client,
    sessao: HeaderMap,
    carrinho: HeaderMap,
}

impl Cliente {
    pub fn new(base: &str, env: impl Fn(&str) -> Option<String>) -> anyhow::Result<Self> {
        let mut sessao = cabecalhos(&SESSAO, &env)?;
        if let Some(t) = env("IFOOD_ACCESS_TOKEN").filter(|t| !t.is_empty()) {
            sessao.insert("authorization", secreto("IFOOD_ACCESS_TOKEN", &format!("Bearer {t}"))?);
        }
        let http = wreq::Client::builder()
            .emulation(Emulation::Chrome149)
            .cookie_store(true)
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(30))
            .build()?;
        Ok(Self { base: base.to_string(), http, sessao, carrinho: cabecalhos(&CARRINHO, &env)? })
    }

    pub async fn ler(&self, caminho: &str, query: &[Par]) -> Result<Value, Erro> {
        self.chamar(Method::GET, caminho, query, None).await
    }

    pub async fn chamar(&self, metodo: Method, caminho: &str, query: &[Par], corpo: Option<&Value>) -> Result<Value, Erro> {
        let query: Vec<_> = query.iter().filter_map(|(k, v)| Some((k, v.as_ref()?))).collect();
        let mut pedido = self
            .http
            .request(metodo, format!("{}{caminho}", self.base))
            .headers(self.sessao.clone())
            .header("accept", "application/json")
            .query(&query);
        if caminho.starts_with("/v1/carts") {
            pedido = pedido.headers(self.carrinho.clone());
        }
        if let Some(c) = corpo {
            pedido = pedido.json(c);
        }
        let resp = pedido.send().await?;
        if resp.headers().get("cf-mitigated").is_some_and(|v| v == "challenge") {
            return Err(Erro::Desafio);
        }
        match resp.status() {
            StatusCode::UNAUTHORIZED => Err(Erro::SemSessao),
            s if !s.is_success() => Err(Erro::Status(s)),
            _ => {
                let corpo = resp.bytes().await?;
                if corpo.is_empty() { Ok(Value::Null) } else { Ok(serde_json::from_slice(&corpo)?) }
            }
        }
    }
}

/// O id entra no caminho da URL: só o que cabe num segmento, para não alcançar outra rota.
pub fn id(s: &str) -> Result<&str, Erro> {
    let ok = (1..=64).contains(&s.len()) && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if ok { Ok(s) } else { Err(Erro::Id(s.to_string())) }
}

fn cabecalhos(pares: &[(&'static str, &str)], env: impl Fn(&str) -> Option<String>) -> anyhow::Result<HeaderMap> {
    let mut h = HeaderMap::new();
    for (nome, variavel) in pares {
        if let Some(v) = env(variavel).filter(|v| !v.is_empty()) {
            h.insert(HeaderName::from_static(nome), secreto(variavel, &v)?);
        }
    }
    Ok(h)
}

fn secreto(variavel: &str, valor: &str) -> anyhow::Result<HeaderValue> {
    let mut v = HeaderValue::from_str(valor).with_context(|| format!("{variavel} tem caractere que não cabe num cabeçalho"))?;
    v.set_sensitive(true);
    Ok(v)
}
