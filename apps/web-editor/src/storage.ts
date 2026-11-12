// Simpanan lokal untuk isi dokumen dan preferensi. localStorage bisa tidak tersedia (mode privat,
// data situs diblokir) atau penuh; editor tetap bekerja, hanya tidak menyimpan.

const PREFIX = 'dim-editor:';

export type Key = 'doc' | 'fileName' | 'panelWidth' | 'autoUpdate' | 'theme';

export interface Storage {
	/** False kalau localStorage tidak bisa dipakai sama sekali. */
	readonly available: boolean;
	get(key: Key): string | null;
	set(key: Key, value: string): void;
}

export function createStorage(backend: () => globalThis.Storage = () => window.localStorage): Storage {
	let store: globalThis.Storage | null = null;
	try {
		const s = backend();
		const probe = `${PREFIX}probe`;
		s.setItem(probe, '1');
		s.removeItem(probe);
		store = s;
	} catch {
		store = null;
	}
	return {
		available: store !== null,
		get(key) {
			try {
				return store?.getItem(PREFIX + key) ?? null;
			} catch {
				return null;
			}
		},
		set(key, value) {
			try {
				store?.setItem(PREFIX + key, value);
			} catch {
				// Kuota penuh atau akses dicabut di tengah jalan: perubahan tetap ada di editor.
			}
		},
	};
}
