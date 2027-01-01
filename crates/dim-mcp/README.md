# dim-mcp

A read-only MCP server for one Dim project. Each tool call recompiles the saved entry file with the Rust SDK, including its `dim.config`, imports and amendments. Compilation errors appear in the tool response so you can fix the project and retry in the same session.

## Setup

From the repository root, run `cargo build --release -p dim-mcp`. Add a stdio server to your MCP client and replace both absolute paths in this example.

```json
{
  "mcpServers": {
    "dim": {
      "command": "/path/to/dim/target/release/dim-mcp",
      "args": ["/path/to/dim/packages/sdk-typescript/test/fixtures/shop/main.dim"]
    }
  }
}
```

Restart the client and ask “Who writes to shop.db, and which flows could a schema change affect?” To switch projects, change the entry argument and restart the server. The entry folder defines the project boundary. The loader checks canonical paths and rejects files outside that folder, including symlink targets. Tools accept no filesystem paths. Source links in the model are metadata and the server never follows them. Only connect a client you trust with the model and diagnostics.

## Tools

| Tool | Example arguments | Result |
| --- | --- | --- |
| `dim_search` | `{"query":"postgres"}` | Case-insensitive substring search over element IDs, names and keywords, plus environment IDs and names. Use `{}` for the inventory. |
| `dim_inspect` | `{"id":"checkout"}` | Matching elements, relations, flows and environments with source locations, plus groups, decisions, rules and views. Includes element children or the full flow branch structure. |
| `dim_dependencies` | `{"id":"shop.api"}` | Outgoing edges, including internal edges. |
| `dim_callers` | `{"id":"shop.api.checkout.post"}` | Incoming `call` relations. |
| `dim_writers` | `{"id":"shop.db"}` | Incoming `write` relations. |
| `dim_impact` | `{"id":"shop.db"}` | Reverse reachability with minimum hop counts, one supporting edge per dependent and potentially affected flows. |
| `dim_path` | `{"from":"customer","to":"shop.db"}` | One shortest directed path between exact IDs. An unreachable target gives `found: false`. |
| `dim_flows` | `{"id":"insertOrder"}` | Flows using a relation or touching an element, including nested branches. Use `{}` for all flows. |

Dependencies, callers, writers, impact and flow filters include descendants of the selected element. Graph traversal follows declared architecture relations (including structural ones) and explicit endpoint-to-handler links. Handler edges have `op: "handler"` and a null relation ID. Deployment details are available through environment inspection. Impact includes flows touching the selected subtree or any reachable dependent. This is a conservative estimate based on the model. A sequence of flow steps alone does not establish a graph edge.

The transport uses newline-delimited JSON-RPC on stdin and stdout. Successful calls provide the same JSON in structured content and text. Run `cargo test -p dim-mcp` to exercise the server against the shop project.

## Verify with the MCP TypeScript SDK client

From the repository root run `bun install --frozen-lockfile`,
`cargo build -p dim-mcp`, then `node crates/dim-mcp/smoke.mjs` with Node 24.
The client configuration lives in the script's StdioClientTransport options.
It launches the debug binary with a temporary copy of the shop fixture,
lists all eight tools, inspects customer, checks the impact of shop.db on
checkout, then verifies a saved edit and compiler diagnostics in the same session.
It closes the transport and removes the copy on exit. No persistent client
settings are changed. For a persistent client using the setup above, remove the
dim entry from mcpServers and restart to disable it.
