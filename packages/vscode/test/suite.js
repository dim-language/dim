const assert = require('node:assert/strict');
const vscode = require('vscode');
const { workspace, window, commands, languages, Uri } = vscode;

async function waitFor(check) {
  for (let i = 0; i < 100; i++) {
    if (check()) return;
    await new Promise(resolve => setTimeout(resolve, 100));
  }
  assert.fail('Timed out waiting for ' + check);
}

exports.run = async () => {
  assert(workspace.isTrusted);
  const extension = vscode.extensions.getExtension('dim-language.dim-vscode');
  assert(extension);
  if (process.env.DIM_MISSING === 'true') {
    await assert.rejects(extension.activate(), /missing-dim-lsp|ENOENT|couldn't create connection/i);
    return;
  }
  const uri = name => Uri.joinPath(workspace.workspaceFolders[0].uri, name);
  const doc = await workspace.openTextDocument(uri('main.dim'));
  const editor = await window.showTextDocument(doc);
  await waitFor(() => extension.isActive);
  await extension.activate();
  const source = doc.getText();
  const pos = doc.positionAt(source.indexOf('shop.web'));
  const invoke = (name, ...args) => commands.executeCommand('vscode.execute' + name + 'Provider', doc.uri, ...args);
  const defs = await invoke('Definition', pos);
  assert.equal(defs[0].uri.toString(), uri('base.dim').toString());
  const completions = await invoke('CompletionItem', pos.translate(0, 5));
  assert(completions.items.some(item => item.label === 'web'));
  const rename = await invoke('DocumentRename', pos, 'store');
  for (const file of ['main.dim', 'base.dim']) assert.equal(rename.get(uri(file))[0].newText, 'store');
  const edits = await invoke('FormatDocument', {tabSize: 2, insertSpaces: true});
  assert(edits.length);
  await editor.edit(builder => edits.forEach(edit => builder.replace(edit.range, edit.newText)));
  assert.match(doc.getText(), /\nshopping: customer -> shop\.web/);
  await commands.executeCommand("workbench.action.files.revert");
  await editor.edit(builder => builder.delete(new vscode.Range(0, 0, 1, 0)));
  assert(doc.isDirty);
  await waitFor(() => languages.getDiagnostics(doc.uri).some(d => d.code === 'E006' || d.code?.value === 'E006'));
  await commands.executeCommand('workbench.action.files.revert');
  await waitFor(() => !languages.getDiagnostics(doc.uri).length);
  console.log('Dim host checks passed');
};
