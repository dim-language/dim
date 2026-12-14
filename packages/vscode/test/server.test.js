const assert = require("node:assert/strict");
const { spawn } = require("node:child_process");
const { once } = require("node:events");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const { test } = require("node:test");
const { pathToFileURL } = require("node:url");
const { createMessageConnection, StreamMessageReader, StreamMessageWriter } = require("vscode-jsonrpc/node");

test("Dim project over stdio", { timeout: 15000 }, async (t) => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "dim test #"));
  const uri = (name) => pathToFileURL(path.join(root, name)).href;
  const local = path.resolve(__dirname, "../../../target/debug", process.platform === "win32" ? "dim-lsp.exe" : "dim-lsp");
  const server = spawn(process.env.DIM_LSP || (fs.existsSync(local) ? local : "dim-lsp"), [], { stdio: ["pipe", "pipe", "inherit"] });
  t.after(() => {
    server.kill();
    fs.rmSync(root, { recursive: true, force: true });
  });
  await once(server, "spawn");
  const rpc = createMessageConnection(new StreamMessageReader(server.stdout), new StreamMessageWriter(server.stdin));
  const diagnostics = new Map();
  rpc.onNotification("textDocument/publishDiagnostics", (p) => diagnostics.set(p.uri, p.diagnostics));
  rpc.listen();
  const init = await rpc.sendRequest("initialize", { processId: process.pid, rootUri: uri("."), capabilities: {} });
  assert.equal(init.capabilities.textDocumentSync.change, 1);
  await rpc.sendNotification("initialized", {});
  const main = uri("main.dim");
  const base = uri("base.dim");
  const open = (uri, text) => rpc.sendNotification("textDocument/didOpen", {
    textDocument: { uri, text, languageId: "dim", version: 1 },
  });
  const request = (method, params = {}) => rpc.sendRequest("textDocument/" + method, {
    textDocument: { uri: main }, position, ...params,
  });
  fs.writeFileSync(path.join(root, "dim.config"), 'dim "0.6";');
  const source = 'dim "0.6";\nimport "base.dim";\nperson customer "😀"; shopping: customer -> shop.web "Shops" { op use; }';
  const position = { line: 2, character: source.split("\n")[2].indexOf("shop.web") };
  await open(main, source);
  await request("hover");
  assert(diagnostics.get(main).some((d) => d.code === "E601"));
  await open(base, 'dim "0.6";\nsystem shop "Shop" { container web "Web" { role app; } }');
  const def = await request("definition");
  assert.deepEqual(diagnostics.get(main), []);
  assert.deepEqual(diagnostics.get(base), []);
  assert.equal(def.uri, base);
  assert.deepEqual(def.range.start, { line: 1, character: 7 });
  assert.match((await request("hover")).contents.value, /system shop/);
  const refs = await request("references", { context: { includeDeclaration: false } });
  assert.deepEqual(refs.map((r) => r.range.start), [position]);
  const member = { line: 2, character: position.character + 5 };
  assert((await request("completion", { position: member })).some((i) => i.label === "web"));
  assert.deepEqual((await request("prepareRename")).start, position);
  const rename = await request("rename", { newName: "store" });
  assert.deepEqual(rename.changes[base][0], { range: def.range, newText: "store" });
  assert.deepEqual(rename.changes[main][0].range.start, position);
  await assert.rejects(request("rename", { newName: "customer" }), /invalidate/);
  const second = uri("second.dim");
  await open(second, 'dim "0.6";\nimport "base.dim";');
  await assert.rejects(request("rename", { newName: "store" }), /multiple open entry points/);
  await rpc.sendNotification("textDocument/didClose", { textDocument: { uri: second } });
  assert((await request("formatting", { options: { tabSize: 2, insertSpaces: true } }))[0].newText.includes("shop.web"));
  await rpc.sendNotification("textDocument/didChange", {
    textDocument: { uri: main, version: 2 }, contentChanges: [{ text: 'person buyer "Buyer";' }],
  });
  await request("formatting");
  const errors = diagnostics.get(main);
  assert.equal(errors[0].code, "E006");
  const fixes = await request("codeAction", { range: errors[0].range, context: { diagnostics: errors } });
  assert.equal(fixes[0].edit.changes[main][0].newText, 'dim "0.6";\n');
  await rpc.sendNotification("textDocument/didClose", { textDocument: { uri: main } });
  await rpc.sendRequest("shutdown");
  assert.deepEqual(diagnostics.get(main), []);
  const exit = once(server, "exit");
  await rpc.sendNotification("exit");
  assert.equal((await exit)[0], 0);
  rpc.dispose();
});
