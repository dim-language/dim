import { runtimeSourceHash } from './runtime-source.mjs';
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { copyFile, mkdir, mkdtemp, readFile, readdir, rename, rm, writeFile } from 'node:fs/promises';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../', import.meta.url));
const target = join(root, 'target');
const output = join(target, 'dim-runtime');
const bindgenVersion = '0.2.130';
const platform = 'wasm32-unknown-unknown';

function run(command, args, capture = false, env = process.env) {
	return execFileSync(command, args, { cwd: root, env, encoding: 'utf8', stdio: capture ? undefined : 'inherit' });
}

const sourceSha256 = await runtimeSourceHash();
const bindgen = run('wasm-bindgen', ['--version'], true).trim();
if (bindgen !== `wasm-bindgen ${bindgenVersion}`) {
	throw new Error(`Expected wasm-bindgen ${bindgenVersion}, found ${bindgen}`);
}
const cargo = run('rustup', ['which', 'cargo'], true).trim();
const rustc = run('rustup', ['which', 'rustc'], true).trim();
run(cargo, ['build', '--locked', '-p', 'dim-web', '--target', platform, '--release', '--target-dir', target], false, { ...process.env, RUSTC: rustc });
const metadata = JSON.parse(run(cargo, ['metadata', '--locked', '--format-version', '1', '--filter-platform', platform], true));
const crate = metadata.packages.find(({ name, source }) => name === 'dim-web' && source === null);
const nodeById = new Map(metadata.resolve.nodes.map((node) => [node.id, node]));
const dependencies = new Set([crate.id]);
for (const id of dependencies) {
	for (const dependency of nodeById.get(id).dependencies) dependencies.add(dependency);
}

const notices = ['Third-party licenses for the bundled DIM WebAssembly runtime.'];
for (const pkg of metadata.packages.filter(({ id, source }) => source && dependencies.has(id))) {
	const dir = dirname(pkg.manifest_path);
	const files = (await readdir(dir)).filter((name) => /^(LICENSE|NOTICE|COPYING|COPYRIGHT)([.-]|$)/.test(name)).sort();
	if (files.length === 0) throw new Error(`Missing license text for ${pkg.name} ${pkg.version}`);
	notices.push(`=== ${pkg.name} ${pkg.version} (${pkg.license}) ===`);
	for (const name of files) notices.push(`${name}\n${(await readFile(join(dir, name), 'utf8')).trimEnd()}`);
}
const sysroot = run(rustc, ['--print', 'sysroot'], true).trim();
const sysrootDocs = join(sysroot, 'share', 'doc', 'rust');
notices.push('=== Rust standard library ===');
const libraryCopyright = await readFile(join(sysrootDocs, 'COPYRIGHT-library.html'), 'utf8');
notices.push(libraryCopyright.trimEnd());
const rustLicenses = join(sysrootDocs, 'licenses');
for (const name of (await readdir(rustLicenses)).sort()) {
	notices.push(`${name}\n${(await readFile(join(rustLicenses, name), 'utf8')).trimEnd()}`);
}

await mkdir(target, { recursive: true });
const staging = await mkdtemp(join(target, '.dim-runtime-'));
try {
	run('wasm-bindgen', [join(target, platform, 'release', 'dim_web.wasm'), '--target', 'web', '--out-dir', staging]);
	await copyFile(join(root, 'crates', 'dim-core', 'vocab.json'), join(staging, 'vocab.json'));
	await copyFile(join(root, 'crates', 'dim-core', 'model.schema.json'), join(staging, 'model.schema.json'));
	const noticeText = notices.join('\n\n').replace(/[ \t]+\r?$/gm, '');
	await writeFile(join(staging, 'THIRD_PARTY_NOTICES.txt'), noticeText + '\n');
	const sha256 = {};
	for (const name of (await readdir(staging)).sort()) {
		sha256[name] = createHash('sha256').update(await readFile(join(staging, name))).digest('hex');
	}
	await writeFile(join(staging, 'manifest.json'), JSON.stringify({ version: crate.version, sourceSha256, sha256 }, null, 2) + '\n');
	await rm(output, { recursive: true, force: true });
	await rename(staging, output);
	if (process.argv.includes('--sync')) {
		const sdk = join(root, 'packages', 'sdk-typescript', 'wasm');
		await mkdir(sdk, { recursive: true });
		for (const name of [...Object.keys(sha256), 'manifest.json']) {
			await copyFile(join(output, name), join(sdk, name));
		}
	}
} finally {
	await rm(staging, { recursive: true, force: true });
}
