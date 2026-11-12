import { beforeAll, describe, expect, test } from 'bun:test';
import { readFileSync } from 'node:fs';
import { initSync } from '../src/wasm/dim.js';
import { compile } from '../src/compiler';

// Modul wasm yang sama dengan yang dipakai browser, dimuat dari disk.
beforeAll(() => {
	initSync({ module: readFileSync(new URL('../src/wasm/dim_bg.wasm', import.meta.url)) });
});

describe('compile (wasm)', () => {
	test('contoh awal editor terkompilasi tanpa error dan punya alur', () => {
		const text = readFileSync(new URL('../../../examples/editor/toko.dim', import.meta.url), 'utf-8');
		const out = compile(text);
		expect(out.diagnostics.filter((d) => d.severity === 'error')).toEqual([]);
		expect(out.model).not.toBeNull();
		expect(out.model!.flows!.length).toBeGreaterThan(0);
		expect(out.model!.nodes[0].span?.file).toBe('main.dim');
	});

	test('sumber rusak: model null, diagnostik berposisi', () => {
		const out = compile('system a {\n  container b;\n');
		expect(out.model).toBeNull();
		expect(out.diagnostics[0]).toMatchObject({ severity: 'error', code: 'E001' });
	});

	test('dokumen kosong menghasilkan model kosong', () => {
		const out = compile('');
		expect(out.model?.nodes).toEqual([]);
		expect(out.diagnostics).toEqual([]);
	});
});
