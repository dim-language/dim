import { beforeAll, describe, expect, test } from 'bun:test';
import { readFileSync } from 'node:fs';
import { initSync } from '../src/wasm/dim.js';
import { compile } from '../src/compiler';

// Modul wasm yang sama dengan yang dipakai browser, dimuat dari disk.
beforeAll(() => {
	initSync({ module: readFileSync(new URL('../src/wasm/dim_bg.wasm', import.meta.url)) });
});

const shop = (name: string) => readFileSync(new URL(`../../../examples/shop/${name}`, import.meta.url), 'utf-8');
const SHOP = Object.fromEntries(['main.dim', 'shop.dim', 'payment.dim', 'to-be.dim'].map((n) => [n, shop(n)]));

describe('compile (wasm)', () => {
	test('contoh awal editor terkompilasi tanpa error, punya alur, dan memuat file yang di-import', () => {
		const out = compile('main.dim', SHOP);
		expect(out.diagnostics.filter((d) => d.severity === 'error')).toEqual([]);
		expect(out.model!.flows!.length).toBeGreaterThan(0);
		expect(out.files).toEqual(['main.dim', 'shop.dim', 'payment.dim']);
		expect(out.model!.nodes.find((n) => n.id === 'shop.api')!.span?.file).toBe('shop.dim');
	});

	test('file amends sebagai file utama mengubah model dasarnya', () => {
		const out = compile('to-be.dim', SHOP);
		expect(out.diagnostics.filter((d) => d.severity === 'error')).toEqual([]);
		const ids = out.model!.nodes.map((n) => n.id);
		expect(ids).toContain('shop.analytics');
		expect(ids).not.toContain('shop.reports');
	});

	test('import ke file yang tidak ada: E040 di file pengimpor', () => {
		const out = compile('main.dim', { 'main.dim': 'import "hilang.dim";\n' });
		expect(out.model).toBeNull();
		expect(out.diagnostics[0]).toMatchObject({ file: 'main.dim', code: 'E040', line: 1 });
	});

	test('sumber rusak: model null, diagnostik berposisi', () => {
		const out = compile('main.dim', { 'main.dim': 'system a {\n  container b;\n' });
		expect(out.model).toBeNull();
		expect(out.diagnostics[0]).toMatchObject({ severity: 'error', code: 'E001', file: 'main.dim' });
	});

	test('dokumen kosong menghasilkan model kosong', () => {
		const out = compile('main.dim', { 'main.dim': '' });
		expect(out.model?.nodes).toEqual([]);
		expect(out.diagnostics).toEqual([]);
	});
});
