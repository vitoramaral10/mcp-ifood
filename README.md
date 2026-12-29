# mcp-ifood

Unofficial [MCP](https://modelcontextprotocol.io) server for a
personal iFood account, over stdio. Not affiliated with iFood. It reads the
account and the catalog and builds carts; it never places an order.

## Status

**The protocol side works; the iFood side does not yet.** `www.ifood.com.br`
sits behind a Cloudflare managed challenge that this server does not solve, so
tool calls currently return an error saying so. The routes have only been
tested against a mock.

iFood's official API is for merchants and partners; there is no public one for
customers. The routes used here come from
[AriOliv/ifood-mcp](https://github.com/AriOliv/ifood-mcp) (MIT).

## Tools

| Area | Tools |
|---|---|
| Account | `perfil`, `enderecos`, `contatos`, `identidades`, `fidelidade`, `formas_de_pagamento`, `beneficios` |
| Orders | `pedidos`, `pedido`, `repetir_pedido` (reads the items of a past order) |
| Discovery | `buscar`, `filtros`, `inicio`, `pagina`, `categorias` |
| Restaurant | `restaurante`, `cardapio`, `item`, `itens_ja_pedidos`, `avaliacoes`, `pagamentos_do_restaurante` |
| Cart (writes) | `criar_carrinho`, `definir_entrega`, `definir_pagamento` |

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
| `IFOOD_ACCESS_KEY`, `IFOOD_SECRET_KEY` | `access_key`, `secret_key`, on cart calls only |

Logs go to stderr; set the level with `RUST_LOG`.

## License

MIT
