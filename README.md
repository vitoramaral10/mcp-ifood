# mcp-ifood

Unofficial, read-only [MCP](https://modelcontextprotocol.io) server for a
personal iFood account, over stdio. Not affiliated with iFood.

## Status

**The protocol side works; the iFood side does not yet.** `www.ifood.com.br`
sits behind a Cloudflare managed challenge that this server does not solve, so
tool calls currently return an error saying so. The routes have only been
tested against a mock.

iFood's official API is for merchants and partners; there is no public one for
customers. The routes used here come from
[AriOliv/ifood-mcp](https://github.com/AriOliv/ifood-mcp) (MIT).

## Tools

| Tool | What it does |
|---|---|
| `buscar` | Search restaurants and items near a coordinate |
| `cardapio` | A restaurant's menu, by the id returned from `buscar` |
| `pedidos` | Past orders of the account (needs a token) |

Nothing here builds a cart or places an order.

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
      "env": { "IFOOD_ACCESS_TOKEN": "token from your own session (optional)" }
    }
  }
}
```

Logs go to stderr; set the level with `RUST_LOG`.

## License

MIT
