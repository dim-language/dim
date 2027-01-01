---
title: Reference index
description: Look up language rules and SDK interfaces.
---

Looking up a diagnostic? Start with the validation rules. For the structure of a compiled model, open compiler output.

- [TypeScript SDK](/referensi/cli/)
- [dim CLI](/referensi/baris-perintah/)
- [Syntax](/referensi/spesifikasi/sintaks/)
- [Elements, attributes and relations](/referensi/spesifikasi/model/)
- [Validation rules](/referensi/spesifikasi/validasi/)
- [Compiler output](/referensi/spesifikasi/output/)
- [Full language specification](/referensi/spesifikasi/)

## Tool support

| Tool | Software map | Deployment | Review | Lean verification |
| --- | --- | --- | --- | --- |
| CLI | `dev`, `render` | `dev` or `render` with `--environment` | `check`, `lint`, `diff` | `verify` runs Lean in a trusted project |
| Rust SDK | Map projection | Environment projection | Compiler rules, lint and diff | Reads bindings |
| TypeScript SDK | Interactive map | Environment projection | Compiler rules and diagnostics | Reads bindings |
| Editor | Interactive map | Environment picker, zoom and inspection (web and macOS) | Compiler diagnostics | No Lean execution |
| MCP | Graph queries | Inspect environment data with `dim_inspect` | Inspect rules, views and decisions | No Lean execution |
