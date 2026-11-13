import { describe, expect, test } from 'bun:test';
import { freshName, loadProject, nameError, normalizeName, saveProject, type Project } from '../src/project';
import { createStorage } from '../src/storage';

function memory(initial: Record<string, string> = {}) {
	const data = new Map(Object.entries(initial));
	return createStorage(
		() =>
			({
				getItem: (k: string) => data.get(k) ?? null,
				setItem: (k: string, v: string) => void data.set(k, v),
				removeItem: (k: string) => void data.delete(k),
			}) as unknown as globalThis.Storage,
	);
}

const fallback: Project = { files: [{ name: 'main.dim', text: 'system contoh;' }], active: 'main.dim', entry: 'main.dim' };
const two: Project = {
	files: [
		{ name: 'main.dim', text: 'import "shop.dim";' },
		{ name: 'shop.dim', text: 'system shop;' },
	],
	active: 'shop.dim',
	entry: 'main.dim',
};

describe('normalizeName', () => {
	test('menambah .dim dan membuang ./ di depan', () => {
		expect(normalizeName('  shop ')).toBe('shop.dim');
		expect(normalizeName('./systems/shop.dim')).toBe('systems/shop.dim');
	});

	test('menolak nama yang tidak bisa ditulis di path import', () => {
		for (const bad of ['', '  ', 'a b.dim', '../x.dim', 'a//b.dim', '/abs.dim', 'toko"x.dim']) {
			expect(normalizeName(bad)).toBeNull();
		}
	});
});

describe('nameError', () => {
	test('nama kembar ditolak, nama sendiri boleh', () => {
		expect(nameError(two, 'shop', 'main.dim')).toBe('Sudah ada file bernama shop.dim.');
		expect(nameError(two, 'shop.dim', 'shop.dim')).toBeNull();
		expect(nameError(two, 'baru', 'shop.dim')).toBeNull();
	});
});

test('freshName melewati nama yang sudah dipakai', () => {
	expect(freshName(two)).toBe('baru.dim');
	const used: Project = { ...two, files: [...two.files, { name: 'baru.dim', text: '' }, { name: 'baru-2.dim', text: '' }] };
	expect(freshName(used)).toBe('baru-3.dim');
});

describe('loadProject', () => {
	test('tanpa simpanan: salinan contoh', () => {
		const p = loadProject(memory(), fallback);
		expect(p).toEqual(fallback);
		expect(p.files[0]).not.toBe(fallback.files[0]);
	});

	test('simpan lalu muat mengembalikan project yang sama', () => {
		const storage = memory();
		saveProject(storage, two);
		expect(loadProject(storage, fallback)).toEqual(two);
	});

	test('simpanan versi satu file dibaca sebagai project berisi satu file', () => {
		const storage = memory({ 'dim-editor:doc': 'system lama;', 'dim-editor:fileName': 'toko' });
		expect(loadProject(storage, fallback)).toEqual({
			files: [{ name: 'toko.dim', text: 'system lama;' }],
			active: 'toko.dim',
			entry: 'toko.dim',
		});
	});

	test('simpanan rusak atau file aktif yang sudah tidak ada tidak membuat editor gagal', () => {
		expect(loadProject(memory({ 'dim-editor:files': '{rusak' }), fallback)).toEqual(fallback);
		const storage = memory({
			'dim-editor:files': JSON.stringify(two.files),
			'dim-editor:active': 'hilang.dim',
			'dim-editor:entry': 'hilang.dim',
		});
		expect(loadProject(storage, fallback)).toMatchObject({ active: 'main.dim', entry: 'main.dim' });
	});
});
