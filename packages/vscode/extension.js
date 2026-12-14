const vscode = require("vscode");
const { LanguageClient, TransportKind } = require("vscode-languageclient/node");

let client;

async function activate(context) {
  const command = vscode.workspace.getConfiguration("dim").get("serverPath", "dim-lsp");
  const watcher = vscode.workspace.createFileSystemWatcher("**/{*.dim,dim.config}");
  context.subscriptions.push(watcher);
  client = new LanguageClient(
    "dim",
    "Dim",
    { command, transport: TransportKind.stdio },
    {
      documentSelector: [{ scheme: "file", language: "dim" }],
      synchronize: { fileEvents: watcher },
    },
  );
  try {
    await client.start();
  } catch (error) {
    vscode.window.showErrorMessage(
      `Failed to start ${command}. Install dim-lsp or set dim.serverPath and reload the window. ${error.message}`,
    );
    throw error;
  }
}

function deactivate() {
  return client?.stop();
}

module.exports = { activate, deactivate };
