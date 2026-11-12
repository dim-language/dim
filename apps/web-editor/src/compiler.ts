// Compiler dim (crates/dim-wasm) di browser. File di ./wasm dihasilkan `moon run dim-wasm:build`.

import type { DimModel } from '@dim/zoom-map';
import init, { compile as compileJson } from './wasm/dim.js';

export interface Diagnostic {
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
}

/** Muat modul WebAssembly. Gagal kalau browser tidak mendukung WebAssembly atau file tidak bisa diambil. */
export async function loadCompiler(): Promise<void> {
	await init();
}

export function compile(text: string): CompileResult {
	return JSON.parse(compileJson(text)) as CompileResult;
}
