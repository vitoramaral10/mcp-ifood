# mcp-ifood

Work in progress. The goal is an MCP server for a personal iFood account; what
exists today is the HTTP client layer and a probe binary.

iFood has no public API, so the client has to look like a real browser down to
the TLS and HTTP/2 layers — plain `reqwest` with spoofed headers is rejected.
This uses [`wreq`](https://github.com/0x676e67/wreq) with the Chrome profiles
from [`wreq-util`](https://github.com/0x676e67/wreq-util).

## Status

Not usable yet. `www.ifood.com.br` sits behind a Cloudflare managed challenge,
which a pure HTTP client cannot answer: the probe returns `403` with the
`Just a moment...` interstitial. Matching the browser fingerprint is necessary
but not sufficient — a real browser still has to mint the clearance cookie.

No MCP tools are implemented.

## Build

Needs `cmake` and `go` on the first build (BoringSSL is compiled from source).

```sh
cargo build --release
./target/release/mcp-ifood
```

## License

MIT
