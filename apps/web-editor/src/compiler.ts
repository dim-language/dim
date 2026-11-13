// Compiler dim (crates/dim-wasm) di browser. File di ./wasm dihasilkan `moon run dim-wasm:build`.

import type { DimModel } from '@dim/zoom-map';
import init, { compile as compileJson } from './wasm/dim.js';

export interface Diagnostic {
	/** Nama file tempat diagnostik ini berada, sama dengan `span.file` di model. */
	file: string;
	severity: 'error' | 'warning';
	code: string;
	message: string;
	/** Mulai dari 1; kolom dihitung per karakter, sama dengan `span` di model. */
	line: number;
	col: number;
	endLine: number;
	endCol: number;
}

export interface CompileResult {
	/** `null` kalau ada minimal satu error. */
	model: DimModel | null;
	diagnostics: Diagnostic[];
	/** File yang ikut dimuat: file utama, lalu yang terjangkau lewat `import`/`amends`. */
	files: string[];
}

/** Muat modul WebAssembly. Gagal kalau browser tidak mendukung WebAssembly atau file tidak bisa diambil. */
export async function loadCompiler(): Promise<void> {
	await init();
}

/** Kompilasi file `entry`; `files` adalah semua file project sebagai `{ nama: isi }`. */
export function compile(entry: string, files: Record<string, string>): CompileResult {
	return JSON.parse(compileJson(entry, JSON.stringify(files))) as CompileResult;
}
