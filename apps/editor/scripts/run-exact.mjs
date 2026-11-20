import { existsSync } from 'node:fs';
import { homedir } from 'node:os';
import { delimiter, resolve } from 'node:path';

const cargoBin = resolve(process.env.CARGO_HOME || resolve(homedir(), '.cargo'), 'bin');
const rustup = process.platform === 'win32' ? 'rustup.exe' : 'rustup';

// Exact sets RUSTUP_TOOLCHAIN for web builds, which standalone Rust binaries ignore.
if (existsSync(resolve(cargoBin, rustup))) {
	process.env.PATH = [cargoBin, process.env.PATH].filter(Boolean).join(delimiter);
}

await import('../exact.mjs');
