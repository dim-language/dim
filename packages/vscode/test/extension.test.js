const assert = require("node:assert/strict");
const { readFileSync } = require("node:fs");
const { test } = require("node:test");
const vm = require("node:vm");
const manifest = require("../package.json");

test("the Dim client selects both document types and launches the configured executable", async () => {
  const language = manifest.contributes.languages[0];
  assert(language.extensions.includes(".dim"));
  assert(language.filenames.includes("dim.config"));
  assert.equal(require("../language-configuration.json").comments.lineComment, "//");
  const watcher = {};
  let started = false;
  class LanguageClient {
    constructor(id, title, server, client) {
      assert.equal(id, language.id);
      assert.equal(server.command, "/tools/dim-lsp");
      assert.equal(server.transport, "stdio");
      assert.equal(client.documentSelector[0].language, language.id);
      assert.equal(client.documentSelector[0].scheme, "file");
      assert.equal(client.synchronize.fileEvents, watcher);
    }
    async start() { started = true; }
    async stop() { started = false; }
  }
  const modules = {
    vscode: {
      workspace: {
        getConfiguration: (section) => ({
          get: (key) => section === "dim" && key === "serverPath" && "/tools/dim-lsp",
        }),
        createFileSystemWatcher: () => watcher,
      },
    },
    "vscode-languageclient/node": { LanguageClient, TransportKind: { stdio: "stdio" } },
  };
  const module = {};
  vm.runInNewContext(readFileSync(require.resolve(".."), "utf8"), { module, require: (name) => modules[name] });
  const context = { subscriptions: [] };
  await module.exports.activate(context);
  assert(started);
  assert(context.subscriptions.includes(watcher));
  await module.exports.deactivate();
  assert(!started);
});
