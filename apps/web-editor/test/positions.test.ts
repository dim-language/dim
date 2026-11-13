import { describe, expect, test } from 'bun:test';
import { Text } from '@codemirror/state';
import type { DimModel, DimNode } from '@dim/zoom-map';
import { lineColToOffset, nodeAt, offsetToLineCol, spanContains } from '../src/positions';

const doc = (s: string) => Text.of(s.split('\n'));

describe('lineColToOffset / offsetToLineCol', () => {
	test('ASCII: kolom sama dengan offset di baris', () => {
		const d = doc('system a;\na -> b;');
		expect(lineColToOffset(d, 2, 6)).toBe(15);
		expect(offsetToLineCol(d, 15)).toEqual({ line: 2, col: 6 });
	});

	test('karakter non-ASCII di BMP (é, ó) tetap satu kolom dan satu unit UTF-16', () => {
		const d = doc('system a "Tokó"; a -> x;');
		const col = [...'system a "Tokó"; a -> '].length + 1;
		const offset = lineColToOffset(d, 1, col);
		expect(d.sliceString(offset, offset + 1)).toBe('x');
		expect(offsetToLineCol(d, offset)).toEqual({ line: 1, col });
	});

	test('emoji: satu kolom compiler, dua unit UTF-16', () => {
		const line = 'system a "Toko 🛒🧾"; a -> x;';
		const d = doc(`// baris pertama\n${line}`);
		const col = [...line.slice(0, line.indexOf('x'))].length + 1;
		const offset = lineColToOffset(d, 2, col);
		expect(d.sliceString(offset, offset + 1)).toBe('x');
		// Dua emoji = dua kolom, tapi empat unit UTF-16.
		expect(offset - d.line(2).from).toBe(col - 1 + 2);
		expect(offsetToLineCol(d, offset)).toEqual({ line: 2, col });
	});

	test('posisi di luar dokumen dijepit', () => {
		const d = doc('ab\ncd');
		expect(lineColToOffset(d, 9, 1)).toBe(d.length);
		expect(lineColToOffset(d, 1, 99)).toBe(2);
		expect(lineColToOffset(d, 0, 1)).toBe(0);
	});
});

const span = (line: number, col: number, endLine: number, endCol: number) => ({ file: 'main.dim', line, col, endLine, endCol });
const node = (id: string, s: ReturnType<typeof span>): DimNode => ({
	id,
	kind: 'system',
	name: id,
	parent: null,
	tech: null,
	external: false,
	span: s,
});

describe('nodeAt', () => {
	const model: DimModel = {
		version: '0.3',
		nodes: [node('shop', span(1, 1, 6, 2)), node('shop.api', span(2, 3, 4, 4)), node('shop.web', span(5, 3, 5, 20))],
		edges: [],
	};

	test('memilih elemen terdalam', () => {
		expect(nodeAt(model, { line: 3, col: 5 }, 'main.dim')).toBe('shop.api');
		expect(nodeAt(model, { line: 5, col: 10 }, 'main.dim')).toBe('shop.web');
		expect(nodeAt(model, { line: 1, col: 3 }, 'main.dim')).toBe('shop');
	});

	test('kursor tepat setelah } masih di elemennya', () => {
		expect(spanContains(span(2, 3, 4, 4), { line: 4, col: 4 })).toBe(true);
		expect(nodeAt(model, { line: 4, col: 4 }, 'main.dim')).toBe('shop.api');
	});

	test('elemen dari file lain tidak ikut', () => {
		expect(nodeAt(model, { line: 3, col: 5 }, 'shop.dim')).toBeNull();
	});

	test('di luar semua elemen', () => {
		expect(nodeAt(model, { line: 8, col: 1 }, 'main.dim')).toBeNull();
	});
});
