import { createHash } from 'node:crypto';
import { readdir, readFile } from 'node:fs/promises';
import { join, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../', import.meta.url));

// Hash portable source paths and contents. WASM binaries can embed host-specific paths.
export async function runtimeSourceHash() {
	const inputs = ['Cargo.toml', 'Cargo.lock', 'rust-toolchain.toml', 'crates/dim-core/vocab.json', 'crates/dim-core/model.schema.json'];
	for (const crate of ['crates/dim-core', 'crates/dim-sdk', 'crates/dim-web']) {
		inputs.push(`${crate}/Cargo.toml`);
		for (const file of await readdir(join(root, crate, 'src'), { recursive: true })) {
			if (file.endsWith('.rs')) inputs.push(`${crate}/src/${file.split(sep).join('/')}`);
		}
	}
	const hash = createHash('sha256');
	for (const path of inputs.sort()) {
		hash.update(path).update('\0').update(await readFile(join(root, path))).update('\0');
	}
	return hash.digest('hex');
}
