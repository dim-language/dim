// Check dependency direction before Cargo feature unification can mask a leak.
import { execFileSync } from 'node:child_process';
import { readdirSync, readFileSync } from 'node:fs';
import assert from 'node:assert/strict';

const root = new URL('../', import.meta.url);
const { packages } = JSON.parse(execFileSync('cargo', ['metadata', '--no-deps', '--locked', '--format-version', '1'], { cwd: root }));
const allowed = new Map([
	['dim-core', []],
	['dim-sdk', ['dim-core']],
	['dim', ['dim-sdk']],
	['dim-web', ['dim-sdk']],
	['dim-cli', ['dim']],
	['dim-lsp', ['dim']],
	['dim-mcp', ['dim']],
]);
for (const pkg of packages) {
	const deps = pkg.dependencies.filter((d) => d.path && d.kind !== 'dev').map((d) => d.name);
	for (const dep of deps) {
		assert(allowed.get(pkg.name)?.includes(dep), 'Unexpected dependency ' + pkg.name + ' -> ' + dep);
	}
	if (pkg.name === 'dim' || pkg.name === 'dim-sdk') {
		for (const feature of ['map', 'edit']) {
			assert.deepEqual(pkg.features[feature], pkg.name === 'dim' ? ['dim-sdk/' + feature] : [],
				pkg.name + ' must keep ' + feature + ' independent');
		}
	}
}

const domain = new URL('crates/dim-core/src/domain/', root);
for (const file of readdirSync(domain, { recursive: true })) {
	if (!file.endsWith('.rs')) continue;
	const source = readFileSync(new URL(file, domain), 'utf8').replace(/\/\/.*$/gm, '');
	assert.doesNotMatch(source, /\b(?:ast|syntax|resolution|compiler|parser|lexer|diagnostics|diag|i18n|load|fs|process)\s*(?:::|as\b|[,};])/, file);
}

// The editor belongs to Exact's generated workspace. Inspect its manifest
// directly so this check does not need an Exact checkout.
const editor = Bun.TOML.parse(readFileSync(new URL('apps/editor/data/Cargo.toml', root), 'utf8'));
assert.equal(editor.dependencies.dim.path, '../../../packages/sdk-rust');
for (const [key, dep] of Object.entries(editor.dependencies)) {
	if (key !== 'dim') assert(!dep.path && !/^dim-/.test(dep.package ?? key), 'Editor bypasses public SDK via ' + key);
}
