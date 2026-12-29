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

const FERRAMENTAS: usize = 36;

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
        assert_eq!(
            escritas,
            [
                "adicionar_itens",
                "alterar_item",
                "aplicar_cupom",
                "cadastrar_endereco",
                "criar_carrinho",
                "definir_entrega",
                "definir_pagamento"
            ],
            "{nome}"
        );
        sut.cancel().await.unwrap();
    }
}

/// Uma linha por ferramenta: argumentos, e o método e a URL que devem sair.
#[tokio::test]
async fn cada_ferramenta_chama_a_sua_rota() {
    let ifood = MockServer::start().await;
    Mock::given(any()).respond_with(ResponseTemplate::new(200).set_body_json(json!({"ok": 1}))).mount(&ifood).await;
    let sut = conectar(&ifood).await;
    let local = json!({"latitude": -23.5, "longitude": -46.6});
    let com_local = |v: Value| {
        let mut v = v;
        v.as_object_mut().unwrap().extend(local.as_object().unwrap().clone());
        v
    };
    let loja = json!({"restaurante": "r1"});
    let item = json!({"id": "i1", "quantidade": 2});
    let casos = [
        ("perfil", json!({}), "GET /v1/customers/me"),
        ("enderecos", json!({}), "GET /v1/customers/me/addresses"),
        (
            "cadastrar_endereco",
            com_local(json!({"rua": "R", "numero": "1", "bairro": "B", "cidade": "C", "estado": "SP", "cep": "01310100"})),
            "POST /v1/customers/me/addresses",
        ),
        ("contatos", json!({}), "GET /v1/customers/me/contact-methods"),
        ("identidades", json!({}), "GET /v1/customers/me/external-identities"),
        ("privacidade", json!({}), "GET /v1/customers/me/data-privacy/preferences"),
        ("conversas", json!({}), "GET /v1/customers/me/chats/summary"),
        ("fidelidade", json!({}), "GET /v1/customers/me/loyalty-cards"),
        ("formas_de_pagamento", json!({}), "GET /v1/payments/br/wallet/payment-methods"),
        ("filtros", json!({}), "GET /v6/filter-options/IFOOD/BR"),
        ("pedidos", json!({}), "GET /v4/customers/me/orders?page=0&size=10"),
        ("pedido", json!({"pedido": "p1"}), "GET /v3/customers/me/orders/p1"),
        ("acompanhar_pedido", json!({"pedido": "p1"}), "GET /v1/customers/me/orders/p1/events"),
        ("rastrear_entrega", json!({"pedido": "p1"}), "GET /v1/customers/me/orders/p1/tracking"),
        ("repetir_pedido", json!({"pedido": "p1", "latitude": 1.5}), "GET /v1/customers/me/orders/p1/reorder?lat=1.5"),
        ("beneficios", json!({"raio_km": 5, "restaurante": "r1"}), "GET /v3/customers/me/wallet/benefits?distanceInKm=5&merchantId=r1"),
        (
            "buscar",
            com_local(json!({"termo": "pão & suco", "limite": 999})),
            "POST /v2/cardstack/search/results?alias=SEARCH_RESULTS_MERCHANT_TAB_GLOBAL&term=p%C3%A3o+%26+suco&channel=IFOOD&latitude=-23.5&longitude=-46.6&size=50",
        ),
        ("inicio", local.clone(), "POST /v2/bm/home?alias=HOME_MULTICATEGORY&channel=IFOOD&latitude=-23.5&longitude=-46.6&size=20"),
        ("pagina", com_local(json!({"pagina": "g1"})), "POST /v1/bm/page/g1?channel=IFOOD&latitude=-23.5&longitude=-46.6"),
        ("categorias", local.clone(), "GET /v2/categories?channel=IFOOD&latitude=-23.5&longitude=-46.6"),
        ("restaurante", loja.clone(), "POST /v1/merchant-info/graphql?channel=IFOOD"),
        ("cardapio", loja.clone(), "GET /v1/merchants/restaurant/r1/catalog"),
        ("item", json!({"restaurante": "r1", "item": "i1"}), "GET /v1/merchants/restaurant/r1/items/i1"),
        ("itens_ja_pedidos", loja.clone(), "GET /v1/customers/me/merchants/r1/items"),
        (
            "avaliacoes",
            loja.clone(),
            "GET /v1/review/evaluations?filterJson=%7B%22page%22%3A1%2C%22pageSize%22%3A30%2C%22restaurantUuid%22%3A%22r1%22%2C%22visible%22%3Atrue%7D",
        ),
        ("pagamentos_do_restaurante", loja, "GET /v1/merchants/r1/payment-methods?tags=delivered_by_ifood"),
        (
            "catalogo_do_mercado",
            com_local(json!({"mercado": "m1"})),
            "GET /v1/merchants/multicategory/m1/catalog?latitude=-23.5&longitude=-46.6",
        ),
        (
            "buscar_no_mercado",
            com_local(json!({"mercado": "m1", "termo": "arroz"})),
            "GET /v2/search/merchants/m1/catalog-items?term=arroz&channel=IFOOD&latitude=-23.5&longitude=-46.6&page=0&size=20&item_from_merchant_ids=m1",
        ),
        (
            "promocoes",
            com_local(json!({"mercado": "m1"})),
            "GET /v1/merchants/m1/promotions?latitude=-23.5&longitude=-46.6&accessPoint=GROCERIES",
        ),
        ("criar_carrinho", json!({"restaurante": "r1", "itens": [item], "endereco": {}, "conta": {}}), "POST /v2/carts"),
        ("ver_carrinho", json!({"carrinho": "c1"}), "GET /v2/carts/c1"),
        ("adicionar_itens", json!({"carrinho": "c1", "itens": [item]}), "POST /v2/carts/c1/items"),
        ("alterar_item", json!({"carrinho": "c1", "item": item}), "PUT /v2/carts/c1/items/i1"),
        ("aplicar_cupom", json!({"carrinho": "c1", "token": "t", "codigo": "X"}), "PUT /v2/carts/c1/voucher"),
        ("definir_entrega", json!({"carrinho": "c1", "entrega": "TAKEOUT"}), "PUT /v2/carts/c1/deliveryMethod"),
        ("definir_pagamento", json!({"carrinho": "c1", "formas": ["f1"]}), "PUT /v2/carts/c1/paymentMethod"),
    ];
    assert_eq!(casos.len(), FERRAMENTAS);
    for (nome, args, quer) in casos {
        assert_eq!(chamar(&sut, nome, args).await, (r#"{"ok":1}"#.to_string(), false), "{nome}");

        let req = ifood.received_requests().await.unwrap().pop().unwrap();
        let query = req.url.query().map(|q| format!("?{q}")).unwrap_or_default();
        assert_eq!(format!("{} {}{query}", req.method, req.url.path()), quer, "{nome}");
        assert_eq!(req.headers["authorization"], "Bearer IFOOD_ACCESS_TOKEN", "{nome}");
    }
}

/// Os corpos seguem as capturas do felipeadeildo/ifood-sdk.
#[tokio::test]
async fn escritas_saem_no_formato_do_ifood() {
    let ifood = MockServer::start().await;
    Mock::given(any()).respond_with(ResponseTemplate::new(200)).mount(&ifood).await;
    let sut = conectar(&ifood).await;
    let item = json!({"id": "i1", "quantidade": 2, "observacao": "sem cebola", "complementos": [{"id": "s1", "quantidade": 1}]});
    let linha = json!({"id": "i1", "quantity": 2, "observation": "sem cebola", "subItems": [{"id": "s1", "quantity": 1}]});
    let casos = [
        (
            "criar_carrinho",
            json!({"restaurante": "r1", "itens": [item], "endereco": {"id": "e1"}, "conta": {"id": "a1"}}),
            json!({"merchant": {"id": "r1"}, "address": {"id": "e1"}, "items": [linha], "account": {"id": "a1"},
                   "delivery": {"id": "DEFAULT", "now": true, "deliveryBy": "IFOOD"},
                   "source": {"name": "web", "platform": "desktop", "requester": "ifood", "parameters": [{ "name": "version", "value": "9.178.5" }]}}),
        ),
        ("adicionar_itens", json!({"carrinho": "c1", "itens": [item]}), json!([linha])),
        ("alterar_item", json!({"carrinho": "c1", "item": item}), linha),
        (
            "definir_entrega",
            json!({"carrinho": "c1", "entrega": "PRIORITY"}),
            json!({"id": "PRIORITY", "mode": "DELIVERY", "now": true, "deliveryBy": "IFOOD"}),
        ),
        ("definir_pagamento", json!({"carrinho": "c1", "formas": ["f1", "f2"]}), json!([{"id": "f1"}, {"id": "f2"}])),
        ("aplicar_cupom", json!({"carrinho": "c1", "token": "t", "campanha": "k1"}), json!({"token": "t", "campaignId": "k1"})),
        (
            "cadastrar_endereco",
            json!({"rua": "R", "numero": "1", "bairro": "B", "cidade": "C", "estado": "SP", "cep": "01310100",
                   "complemento": "ap 2", "latitude": -23.5, "longitude": -46.6}),
            json!({"streetName": "R", "streetNumber": "1", "neighborhood": "B", "city": "C", "state": "SP", "country": "BR",
                   "postalCode": "01310100", "complement": "ap 2", "coordinates": {"latitude": -23.5, "longitude": -46.6}, "provider": "GOOGLE"}),
        ),
    ];
    for (nome, args, quer) in casos {
        // Corpo vazio com 200 é sucesso.
        assert_eq!(chamar(&sut, nome, args).await, ("null".to_string(), false), "{nome}");
        let req = ifood.received_requests().await.unwrap().pop().unwrap();
        assert_eq!(req.body_json::<Value>().unwrap(), quer, "{nome}");
    }
}

#[tokio::test]
async fn cupom_exige_codigo_ou_campanha_e_nao_os_dois() {
    let ifood = MockServer::start().await;
    let sut = conectar(&ifood).await;

    for args in [json!({"carrinho": "c1", "token": "t"}), json!({"carrinho": "c1", "token": "t", "codigo": "X", "campanha": "k1"})] {
        let (texto, erro) = chamar(&sut, "aplicar_cupom", args).await;
        assert!(erro && texto.contains("um dos dois"), "{texto}");
    }
    assert!(ifood.received_requests().await.unwrap().is_empty());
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
