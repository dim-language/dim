# DIM documentation

Documentation and examples for Diagram In Markup in Bahasa Indonesia and English. Run these commands from the repository root.

```sh
bun install --frozen-lockfile
bun run check
bun run --cwd apps/docs build
bun run dev:docs
```

Use Bun 1.4.3 and Node.js 24. The site uses the local [TypeScript SDK](../../packages/sdk-typescript/) to compile the example models and compare their output. The [shop example](examples/shop/main.dim) and the [language specification](src/content/docs/referensi/spesifikasi.md) are maintained here.

The documentation and examples are licensed under [GPL-2.0-only](../../LICENSE).
