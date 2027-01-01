---
title: TypeScript SDK
description: Validate models, export JSON, and format DIM files in TypeScript.
---

## Install

From the dim repository root, run `bun install --frozen-lockfile` followed by `bun run pack:sdk`. Replace the example archive path below with the path printed by Bun.

```sh
npm install /path/to/dim/target/dim-sdk-0.6.0.tgz
```

The SDK includes a WebAssembly runtime. Call and await `initDim()` before using the compiler, formatter, or map.

## Check one file

Save this script as `check.mjs` in the project where you installed the SDK.

```js contoh-tutorial="check.mjs"
```

```sh
node check.mjs shop.dim
```

Exit code `1` means the model failed to compile. Diagnostics include the file, line, and column, along with a code such as `E601` for missing files.

## Compile a project with imports

`compileProject` takes an entry filename and the contents of all project files, including `dim.config`. Use relative paths with `/` separators.

```ts
import { compileProject, formatFile, initDim } from '@dim/sdk';

await initDim();
const files = {
  'dim.config': 'dim "0.6";',
  'main.dim': 'dim "0.6"; import "shop.dim"; person buyer "Buyer"; shopping: buyer -> shop { op use; }',
  'shop.dim': 'dim "0.6"; system shop "Store";',
};

const { model, diagnostics } = compileProject('main.dim', files);
if (model) console.log(JSON.stringify(model));
else console.error(diagnostics);

const formatted = formatFile('main.dim', files['main.dim']);
if (formatted.text !== null) console.log(formatted.text);
```

`createMap(model)` gives you the map state and view model computed by the Rust SDK: `map.view(state, 'en')` returns the boxes, arrows, relations, and flow steps with their text. Call `free()` when you are done. To show the map on a web page, use `renderMapHtml` and `mountAll` from `@dim/sdk/map` with `@dim/sdk/map.css`. The SDK is licensed under `GPL-2.0-only`.

## Deployment maps

Import `projectDeployment` from `@dim/sdk` after initializing the runtime with `await initDim()`. With the shop model, `projectDeployment(model, 'production', ['aws'], 'en')` opens the `aws` node and returns `boxes` and `routes`. Pass `[]` to close all nodes or `null` to open all of them. Each `route.edge.sources` lists original relation IDs and `route.path` contains an SVG path.
