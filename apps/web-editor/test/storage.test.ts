import { describe, expect, test } from 'bun:test';
import { createStorage } from '../src/storage';

class Memory implements Storage {
	private m = new Map<string, string>();
	get length() {
		return this.m.size;
	}
	clear() {
		this.m.clear();
	}
	getItem(k: string) {
		return this.m.get(k) ?? null;
	}
	key(i: number) {
		return [...this.m.keys()][i] ?? null;
	}
	removeItem(k: string) {
		this.m.delete(k);
	}
	setItem(k: string, v: string) {
		this.m.set(k, v);
	}
}

describe('createStorage', () => {
	test('menyimpan dan membaca dengan prefix', () => {
		const backend = new Memory();
		const s = createStorage(() => backend);
		s.set('doc', 'system a;');
		expect(s.available).toBe(true);
		expect(s.get('doc')).toBe('system a;');
		expect(backend.getItem('dim-editor:doc')).toBe('system a;');
	});

	test('localStorage yang melempar error: tidak tersedia, tapi tidak ikut melempar', () => {
		const s = createStorage(() => {
			throw new Error('SecurityError');
		});
		expect(s.available).toBe(false);
		expect(s.get('doc')).toBeNull();
		expect(() => s.set('doc', 'x')).not.toThrow();
	});
});
