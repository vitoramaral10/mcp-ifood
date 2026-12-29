//! Caixa-preta: um cliente rmcp de verdade contra o servidor, com um iFood falso.

use mcp_ifood::ifood::Cliente;
use mcp_ifood::mcp::Servidor;
use rmcp::model::{CallToolRequestParams, ProtocolVersion};
use rmcp::service::RunningService;
use rmcp::transport::TokioChildProcess;
use rmcp::{ClientLifecycleMode, ClientServiceExt, RoleClient, ServiceExt};
use serde_json::{Value, json};
use wiremock::matchers::{any, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const FERRAMENTAS: usize = 24;

/// Uma sessão completa: cada variável vale o próprio nome.
fn ambiente(k: &str) -> Option<String> {
    Some(k.to_string())
}

async fn conectar(ifood: &MockServer) -> RunningService<RoleClient, ()> {
    let sut = Servidor::new(Cliente::new(&ifood.uri(), ambiente).unwrap());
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

        assert_eq!(ferramentas.len(), FERRAMENTAS, "{nome}");
        let mut escritas: Vec<_> =
            ferramentas.iter().filter(|t| t.annotations.as_ref().unwrap().read_only_hint != Some(true)).map(|t| t.name.as_ref()).collect();
        escritas.sort_unstable();
        assert_eq!(escritas, ["criar_carrinho", "definir_entrega", "definir_pagamento"], "{nome}");
        sut.cancel().await.unwrap();
    }
}

/// Uma linha por ferramenta: argumentos, e o método e a URL que devem sair.
#[tokio::test]
async fn cada_ferramenta_chama_a_sua_rota() {
    let ifood = MockServer::start().await;
    Mock::given(any()).respond_with(ResponseTemplate::new(200).set_body_json(json!({"ok": 1}))).mount(&ifood).await;
    let sut = conectar(&ifood).await;
    let l = json!({"latitude": -23.5, "longitude": -46.6});
    let r = json!({"restaurante": "r1"});
    let casos = [
        ("perfil", json!({}), "GET /v1/customers/me"),
        ("enderecos", json!({}), "GET /v1/customers/me/addresses"),
        ("contatos", json!({}), "GET /v1/customers/me/contact-methods"),
        ("identidades", json!({}), "GET /v1/customers/me/external-identities"),
        ("fidelidade", json!({}), "GET /v1/customers/me/loyalty-cards"),
        ("formas_de_pagamento", json!({}), "GET /v1/payments/br/wallet/payment-methods"),
        ("filtros", json!({}), "GET /v6/filter-options/IFOOD/BR"),
        ("pedidos", json!({}), "GET /v4/customers/me/orders?page=0&size=10"),
        ("pedido", json!({"pedido": "p1"}), "GET /v3/customers/me/orders/p1"),
        ("repetir_pedido", json!({"pedido": "p1", "latitude": 1.5}), "GET /v1/customers/me/orders/p1/reorder?lat=1.5"),
        ("beneficios", json!({"raio_km": 5, "restaurante": "r1"}), "GET /v3/customers/me/wallet/benefits?distanceInKm=5&merchantId=r1"),
        (
            "buscar",
            json!({"termo": "pão & suco", "latitude": -23.5, "longitude": -46.6, "limite": 999}),
            "POST /v2/cardstack/search/results?alias=SEARCH_RESULTS_MERCHANT_TAB_GLOBAL&channel=IFOOD&term=p%C3%A3o+%26+suco&latitude=-23.5&longitude=-46.6&size=50",
        ),
        ("inicio", l.clone(), "GET /v2/bm/home?alias=HOME_MULTICATEGORY&channel=IFOOD&latitude=-23.5&longitude=-46.6&size=20"),
        (
            "pagina",
            json!({"pagina": "g1", "latitude": -23.5, "longitude": -46.6}),
            "GET /v1/bm/page/g1?channel=IFOOD&latitude=-23.5&longitude=-46.6",
        ),
        ("categorias", l, "GET /v2/categories?channel=IFOOD&latitude=-23.5&longitude=-46.6"),
        ("restaurante", r.clone(), "POST /v1/merchant-info/graphql?channel=IFOOD"),
        ("cardapio", r.clone(), "GET /v1/merchants/restaurant/r1/catalog"),
        ("item", json!({"restaurante": "r1", "item": "i1"}), "GET /v1/merchants/restaurant/r1/items/i1"),
        ("itens_ja_pedidos", r.clone(), "GET /v1/customers/me/merchants/r1/items"),
        (
            "avaliacoes",
            r.clone(),
            "GET /v1/review/evaluations?filterJson=%7B%22page%22%3A1%2C%22pageSize%22%3A30%2C%22restaurantUuid%22%3A%22r1%22%2C%22visible%22%3Atrue%7D",
        ),
        ("pagamentos_do_restaurante", r, "GET /v1/merchants/r1/payment-methods?tags=delivered_by_ifood"),
        ("criar_carrinho", json!({"restaurante": "r1", "itens": [{"id": "i1", "quantidade": 2}]}), "POST /v1/carts"),
        ("definir_entrega", json!({"carrinho": "c1", "entrega": {"modo": "TAKEOUT"}}), "PUT /v1/carts/c1/deliveryMethod"),
        ("definir_pagamento", json!({"carrinho": "c1", "formas": ["f1"]}), "PUT /v1/carts/c1/paymentMethod"),
    ];
    assert_eq!(casos.len(), FERRAMENTAS);
    for (nome, args, quer) in casos {
        assert_eq!(chamar(&sut, nome, args).await, (r#"{"ok":1}"#.to_string(), false), "{nome}");

        let req = ifood.received_requests().await.unwrap().pop().unwrap();
        let query = req.url.query().map(|q| format!("?{q}")).unwrap_or_default();
        assert_eq!(format!("{} {}{query}", req.method, req.url.path()), quer, "{nome}");
        assert_eq!(req.headers["authorization"], "Bearer IFOOD_ACCESS_TOKEN", "{nome}");
        // As chaves do carrinho não vazam para as outras rotas.
        assert_eq!(req.headers.contains_key("secret_key"), quer.contains("/v1/carts"), "{nome}");
    }
}

#[tokio::test]
async fn carrinho_sai_no_formato_do_ifood() {
    let ifood = MockServer::start().await;
    Mock::given(any()).respond_with(ResponseTemplate::new(200)).mount(&ifood).await;
    let sut = conectar(&ifood).await;
    let casos = [
        (
            "criar_carrinho",
            json!({"restaurante": "r1", "endereco": {"id": "e1"}, "entrega": {"modo": "DEFAULT"},
                   "itens": [{"id": "i1", "quantidade": 2, "observacao": "sem cebola", "complementos": [{"id": "s1"}]}]}),
            json!({"merchant": {"id": "r1"}, "address": {"id": "e1"}, "delivery": {"id": "DEFAULT", "now": true},
                   "items": [{"id": "i1", "quantity": 2, "observation": "sem cebola", "subItems": [{"id": "s1"}]}]}),
        ),
        (
            "definir_entrega",
            json!({"carrinho": "c1", "entrega": {"modo": "PRIORITY", "agora": false}}),
            json!({"id": "PRIORITY", "now": false}),
        ),
        ("definir_pagamento", json!({"carrinho": "c1", "formas": ["f1", "f2"]}), json!(["f1", "f2"])),
    ];
    for (nome, args, quer) in casos {
        // Corpo vazio com 200 é sucesso.
        assert_eq!(chamar(&sut, nome, args).await, ("null".to_string(), false), "{nome}");
        let req = ifood.received_requests().await.unwrap().pop().unwrap();
        assert_eq!(req.body_json::<Value>().unwrap(), quer, "{nome}");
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
async fn id_que_muda_a_rota_nao_chega_ao_ifood() {
    let ifood = MockServer::start().await;
    let sut = conectar(&ifood).await;

    let (texto, erro) = chamar(&sut, "cardapio", json!({"restaurante": "../../customers/me"})).await;

    assert!(erro && texto.contains("inválido"), "{texto}");
    assert!(ifood.received_requests().await.unwrap().is_empty());
}
