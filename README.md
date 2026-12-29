# mcp-ifood

Unofficial [MCP](https://modelcontextprotocol.io) server for a
personal iFood account, over stdio. Not affiliated with iFood. It reads the
account and the catalog, saves addresses and builds carts; it never places an
order.

## Status

**The protocol side works; the iFood side does not yet.** `www.ifood.com.br`
sits behind a Cloudflare managed challenge that this server does not solve, so
tool calls currently return an error saying so. The routes have only been
tested against a mock.

iFood's official API is for merchants and partners; there is no public one for
customers. The routes come from the public projects credited below.

## Tools

| Area | Tools |
|---|---|
| Account | `perfil`, `enderecos`, `contatos`, `identidades`, `privacidade`\*, `conversas`\*, `fidelidade`, `formas_de_pagamento`, `beneficios` |
| Orders | `pedidos`, `pedido`, `acompanhar_pedido`, `rastrear_entrega`\*, `repetir_pedido` (reads the items of a past order) |
| Discovery | `buscar`, `filtros`\*, `inicio`, `pagina`, `categorias` |
| Restaurant | `restaurante`, `cardapio`, `item`, `itens_ja_pedidos`, `avaliacoes`, `pagamentos_do_restaurante` |
| Grocery | `catalogo_do_mercado`\*, `buscar_no_mercado`\*, `promocoes`\* |
| Cart | `ver_carrinho` |
| Writes | `cadastrar_endereco`, `criar_carrinho`, `adicionar_itens`\*, `alterar_item`, `aplicar_cupom`, `definir_entrega`, `definir_pagamento` |

`felipeadeildo/ifood-sdk` has these routes recorded or measured against iFood,
except those marked \*, which are only described by one of the other projects. None has
been confirmed from this server.

Checkout is left out on purpose: it charges real money. Finish the order in the
app or on the site.

## Run

The first build compiles BoringSSL and needs `cmake`, `git`, a C++ compiler and
`libclang`.

```sh
cargo build --release
```

```json
{
  "mcpServers": {
    "ifood": {
      "command": "/path/to/mcp-ifood",
      "env": { "IFOOD_ACCESS_TOKEN": "token from your own session" }
    }
  }
}
```

All variables come from your own logged-in session and are optional, but iFood
is expected to refuse most calls without the token. Treat them as passwords.

| Variable | Sent as |
|---|---|
| `IFOOD_ACCESS_TOKEN` | `authorization: Bearer` |
| `IFOOD_ACCOUNT_ID` | `account_id`, `x-ifood-user-id` |
| `IFOOD_DEVICE_ID` | `x-ifood-device-id` |
| `IFOOD_SESSION_ID` | `x-ifood-session-id` |
| `IFOOD_CLIENT_KEY` | `x-client-application-key` |

Logs go to stderr; set the level with `RUST_LOG`.

## Credits

Routes and request shapes were learned from
[felipeadeildo/ifood-sdk](https://github.com/felipeadeildo/ifood-sdk) (MIT),
[AriOliv/ifood-mcp](https://github.com/AriOliv/ifood-mcp) (MIT),
[hudsonbrendon/ha-ifood](https://github.com/hudsonbrendon/ha-ifood) (MIT) and
[mvanhorn/printing-press-library](https://github.com/mvanhorn/printing-press-library) (Apache-2.0).

## License

MIT
