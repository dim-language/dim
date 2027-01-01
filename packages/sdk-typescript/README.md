# DIM TypeScript SDK

DIM (Diagram In Markup) describes software architecture as a text model you can explore from systems down to code. This SDK wraps the compiled DIM runtime in WebAssembly. See the [documentation and examples](https://dim-lang.site/docs/).

To build a local package, run `bun install --frozen-lockfile` and `bun run pack:sdk` at the repository root. Install the archive from your application using the path printed by Bun.

```sh
npm install /path/to/dim/target/dim-sdk-0.6.0.tgz
```

The SDK has two entries:

- `@dim/sdk` wraps the Rust SDK compiled to WebAssembly. It only passes JSON across and uses no DOM, so it runs in browsers, Node, and Bun. All map rules and map text (Indonesian and English) come from Rust.
- `@dim/sdk/map` is the web map component. It turns the SDK's view model into HTML and handles the camera, side panel tabs, and floating controls.

```ts
import { compileProject, createMap, emptyView, initDim } from '@dim/sdk';

await initDim();
const { model, diagnostics } = compileProject('main.dim', {
  'dim.config': 'dim "0.6";\n',
  'main.dim': `dim "0.6";
person buyer "Buyer";
system shop "Shop";
buy: buyer -> shop { op use; }
`,
});
if (!model) throw new Error(JSON.stringify(diagnostics));

const map = createMap(model);
try {
  const state = map.atZoom(emptyView(), 0.5).state;
  const view = map.view(state, 'en');
  console.log(view.routes.map((route) => `${route.from} → ${route.to}: ${route.meta}`));
} finally {
  map.free();
}
```

The SDK reads and writes DIM 0.6. Every project needs a `dim.config` next to its main file; pass it with the other files. The model follows the language's JSON output format, and its JSON Schema is available as `modelSchema()` or `@dim/sdk/model.schema.json`.

`formatFile` formats one file. Pass a record of files to `compileProject` for models with imports.

For a page, render the map's HTML on the server or in the browser, then mount it:

```ts
import { renderMapHtml, mountAll } from '@dim/sdk/map';
import '@dim/sdk/map.css';

element.innerHTML = renderMapHtml(model, { uid: 'shop', language: 'en' });
await mountAll(element);
```

The map's colours and fonts are `--zm-*` CSS custom properties; set them to match your site. Icons and backgrounds come from the `style` rules in `dim.config`; the `--zm-tone-*` properties set the colour behind each background token.

## Deployment maps

After `await initDim()`, use the compiled shop model to project an environment with selected nodes open.

```ts
import { projectDeployment } from '@dim/sdk';

const view = projectDeployment(model, 'production', ['aws'], 'en');
for (const { edge, path } of view.routes) {
  console.log(edge.from, edge.to, edge.sources, path);
}
```

The third argument accepts node paths. Omit it for full detail or use `[]` to close every node. The result contains boxes with coordinates and placement metadata, SVG paths and source IDs. Infrastructure relation IDs use the `infra:` prefix. Unknown environments throw an error.

## Develop the SDK

Start at the repository root. After changing the Rust core or WASM bindings, run `bun run sync:sdk` there to rebuild the bundled runtime. See [runtime build prerequisites](../../README.md#sdk-runtime-release).

```sh
bun install --frozen-lockfile
cd packages/sdk-typescript
bun run check
bun run test
bun run build
bun scripts/test-package.mjs
```

Use Bun 1.4.3 and Node.js 24. Build and test the SDK with its pinned WASM runtime and vocabulary. See the [SDK reference](https://dim-lang.site/referensi/cli/) for usage.

## Release

Update the SDK version, build and test, and run `npm pack` from `packages/sdk-typescript/`. Attach the tarball and a `SHA256SUMS` file for it to a GitHub release tagged `v<version>`. For the first npm publication, a maintainer with access to `@dim` publishes that tarball. Configure npm Trusted Publishing for `publish.yml` for later releases. The workflow checks the GitHub release checksum before publishing.

## License

Copyright (c) 2026 Muhammad Tsany Qudsi

The SDK and Dim runtime are licensed under [GPL-2.0-only](LICENSE). See [third-party notices](wasm/THIRD_PARTY_NOTICES.txt) for bundled dependencies.
