// Stage the runtime dependency tree, including the language client's shutdown
// helper and license files. Workspace symlinks cannot be shipped in a VSIX.
const fs = require('node:fs');
const path = require('node:path');
const { execFileSync } = require('node:child_process');
const { createRequire } = require('node:module');
const manifest = require('./package.json');
const output = path.resolve(__dirname, '../../target');
fs.mkdirSync(output, { recursive: true });
const stage = fs.mkdtempSync(path.join(output, 'vsix-'));
function copyDeps(from, to) {
  const file = path.join(from, 'package.json');
  for (const name of Object.keys(require(file).dependencies || {})) {
    const base = createRequire(file).resolve.paths(name).find(root =>
      fs.existsSync(path.join(root, name, 'package.json')));
    const dir = fs.realpathSync(path.join(base, name));
    const dest = path.join(to, 'node_modules', name);
    fs.cpSync(dir, dest, {
      recursive: true,
      filter: source => path.basename(source) !== 'node_modules',
    });
    copyDeps(dir, dest);
  }
}
try {
  for (const file of ['extension.js', 'package.json', 'README.md', 'language-configuration.json']) {
    fs.copyFileSync(path.join(__dirname, file), path.join(stage, file));
  }
  fs.copyFileSync(path.join(__dirname, '../../LICENSE'), path.join(stage, 'LICENSE'));
  copyDeps(__dirname, stage);
  const vsix = path.join(output, manifest.name + '-' + manifest.version + '.vsix');
  execFileSync('bunx', ['--package', '@vscode/vsce@4.1.1', 'vsce', 'package', '--out', vsix],
    { cwd: stage, stdio: 'inherit' });
} finally {
  fs.rmSync(stage, { recursive: true, force: true });
}
