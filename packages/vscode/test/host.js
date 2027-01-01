const { runTests } = require('@vscode/test-electron');
const fs = require('node:fs');
const { join, resolve } = require('node:path');
const { tmpdir } = require('node:os');

async function run(missing) {
  const root = fs.mkdtempSync(join(tmpdir(), 'dim-host-'));
  const folder = join(root, 'fixture');
  const profile = join(root, 'profile');
  const server = missing ? join(root, 'missing-dim-lsp') :
    resolve(process.env.DIM_LSP || '../../target/debug/dim-lsp');
  try {
    fs.mkdirSync(folder);
    fs.mkdirSync(join(profile, 'User'), { recursive: true });
    fs.writeFileSync(join(profile, 'User/settings.json'), JSON.stringify({
      'dim.serverPath': server, 'telemetry.telemetryLevel': 'off', 'update.mode': 'none',
    }));
    fs.writeFileSync(join(folder, 'dim.config'), 'dim "0.6";');
    fs.writeFileSync(join(folder, 'base.dim'), 'dim "0.6";\nsystem shop "Shop" { container web "Web" { role app; } }');
    fs.writeFileSync(join(folder, 'main.dim'), 'dim "0.6";\nimport "base.dim";\nperson customer "Customer"; shopping: customer -> shop.web "Shops" { op use; }');
    await runTests({
      version: '1.110.0', vscodeExecutablePath: process.env.VSCODE_EXECUTABLE_PATH,
      extensionDevelopmentPath: resolve(process.env.DIM_EXTENSION || '.'),
      extensionTestsPath: require.resolve('./suite'),
      extensionTestsEnv: { DIM_MISSING: String(missing) },
      launchArgs: [folder, '--disable-extensions', '--disable-workspace-trust', '--skip-welcome',
        '--user-data-dir=' + profile, '--extensions-dir=' + join(root, 'extensions')],
    });
  } finally {
    fs.rmSync(root, { recursive: true, force: true, maxRetries: 3 });
  }
}
run(false).then(() => run(true)).catch(error => { console.error(error); process.exitCode = 1; });
