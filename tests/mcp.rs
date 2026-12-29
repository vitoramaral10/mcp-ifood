//! Caixa-preta: um cliente rmcp de verdade contra o servidor, com um iFood falso.

use mcp_ifood::ifood::Cliente;
use mcp_ifood::mcp::Servidor;
use rmcp::model::{CallToolRequestParams, ProtocolVersion};
use rmcp::service::RunningService;
use rmcp::transport::TokioChildProcess;
use rmcp::{ClientLifecycleMode, ClientServiceExt, RoleClient, ServiceExt};
use serde_json::{Value, json};
use wiremock::matchers::{header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

const LOJA: &str = "0a1b2c3d-0000-4000-8000-000000000001";

async fn conectar(ifood: &MockServer) -> RunningService<RoleClient, ()> {
    let sut = Servidor::new(Cliente::new(&ifood.uri(), Some("t1".into())).unwrap());
    let (do_servidor, do_cliente) = tokio::io::duplex(1 << 16);
    tokio::spawn(async move { sut.serve(do_servidor).await.unwrap().waiting().await });
    ().serve(do_cliente).await.unwrap()
}

/// O texto da resposta e se ela veio com `isError`.
async fn chamar(c: &RunningService<RoleClient, ()>, nome: &'static str, args: Value) -> (String, bool) {
    let r = c.call_tool(CallToolRequestParams::new(nome).with_arguments(args.as_object().unwrap().clone())).await.unwrap();
    let r = serde_json::to_value(r).unwrap();
    (r["content"][0]["text"].as_str().unwrap().to_string(), r["isError"] == json!(true))
}

#[tokio::test]
async fn binario_fala_stdio_nas_duas_formas_de_iniciar() {
    let modos = [
        ("initialize", ClientLifecycleMode::Initialize),
        ("discover", ClientLifecycleMode::Discover { preferred_versions: vec![ProtocolVersion::V_2026_07_28] }),
    ];
    for (nome, modo) in modos {
        let processo = TokioChildProcess::new(tokio::process::Command::new(env!("CARGO_BIN_EXE_mcp-ifood"))).unwrap();
        let sut = ().serve_with_lifecycle(processo, modo).await.unwrap();

        let ferramentas = sut.list_all_tools().await.unwrap();

        let mut nomes: Vec<_> = ferramentas.iter().map(|t| t.name.to_string()).collect();
        nomes.sort();
        assert_eq!(nomes, ["buscar", "cardapio", "pedidos"], "{nome}");
        assert!(ferramentas.iter().all(|t| t.annotations.as_ref().unwrap().read_only_hint == Some(true)), "{nome}");
        sut.cancel().await.unwrap();
    }
}

#[tokio::test]
async fn ferramentas_chamam_a_rota_certa_com_o_token() {
    let ifood = MockServer::start().await;
    let ok = |v: &str| ResponseTemplate::new(200).set_body_json(json!({"rota": v}));
    Mock::given(method("POST"))
        .and(path("/v2/cardstack/search/results"))
        .and(query_param("term", "pão de queijo"))
        .and(query_param("latitude", "-23.55"))
        .and(query_param("size", "50"))
        .and(header("authorization", "Bearer t1"))
        .respond_with(ok("buscar"))
        .mount(&ifood)
        .await;
    Mock::given(path(format!("/v1/merchants/restaurant/{LOJA}/catalog"))).respond_with(ok("cardapio")).mount(&ifood).await;
    Mock::given(path("/v4/customers/me/orders")).and(query_param("page", "0")).respond_with(ok("pedidos")).mount(&ifood).await;
    let sut = conectar(&ifood).await;

    let casos = [
        ("buscar", json!({"termo": "pão de queijo", "latitude": -23.55, "longitude": -46.63, "limite": 999})),
        ("cardapio", json!({"restaurante": LOJA})),
        ("pedidos", json!({})),
    ];
    for (nome, args) in casos {
        assert_eq!(chamar(&sut, nome, args).await, (json!({"rota": nome}).to_string(), false), "{nome}");
    }
}

#[tokio::test]
async fn falha_do_ifood_vira_resultado_com_erro_acionavel() {
    let casos = [
        ("desafio", ResponseTemplate::new(403).insert_header("cf-mitigated", "challenge"), "Cloudflare"),
        ("sem sessão", ResponseTemplate::new(401), "IFOOD_ACCESS_TOKEN"),
        ("outro status", ResponseTemplate::new(500), "status 500"),
        ("corpo ilegível", ResponseTemplate::new(200).set_body_string("<html>"), "ilegível"),
    ];
    for (nome, resposta, quer) in casos {
        let ifood = MockServer::start().await;
        Mock::given(path("/v4/customers/me/orders")).respond_with(resposta).mount(&ifood).await;
        let sut = conectar(&ifood).await;

        let (texto, erro) = chamar(&sut, "pedidos", json!({})).await;

        assert!(erro && texto.contains(quer), "{nome}: {texto}");
    }
}

#[tokio::test]
async fn id_que_nao_e_uuid_nao_chega_ao_ifood() {
    let ifood = MockServer::start().await;
    let sut = conectar(&ifood).await;

    let (texto, erro) = chamar(&sut, "cardapio", json!({"restaurante": "../../customers/me"})).await;

    assert!(erro && texto.contains("inválido"), "{texto}");
    assert!(ifood.received_requests().await.unwrap().is_empty());
}
