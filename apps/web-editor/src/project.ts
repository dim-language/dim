// Project di editor: beberapa file `.dim` di memori. Satu file "utama" menjadi titik masuk compiler;
// file lain ikut ke peta hanya kalau terjangkau dari sana lewat `import` atau `amends`.

import type { Storage } from './storage';

export interface ProjectFile {
	name: string;
	text: string;
}

export interface Project {
	files: ProjectFile[];
	/** File yang sedang dibuka di editor. */
	active: string;
	/** File utama yang dikompilasi. */
	entry: string;
}

const SEGMENT = /^[A-Za-z0-9_.-]+$/;

/**
 * Nama file dalam bentuk yang dipakai `import`: tanpa `./` di depan, selalu berakhiran `.dim`.
 * `null` kalau kosong atau berisi karakter yang tidak bisa ditulis di path import.
 */
export function normalizeName(raw: string): string | null {
	const trimmed = raw.trim().replace(/^(\.\/)+/, '');
	if (trimmed === '') return null;
	const parts = trimmed.split('/');
	if (parts.some((p) => !SEGMENT.test(p) || p === '.' || p === '..')) return null;
	return /\.dim$/i.test(trimmed) ? trimmed : `${trimmed}.dim`;
}

/** Sebab `raw` tidak bisa dipakai sebagai nama file, atau `null` kalau bisa. `current` adalah nama file yang sedang diganti. */
export function nameError(project: Project, raw: string, current?: string): string | null {
	if (raw.trim() === '') return 'Nama file tidak boleh kosong.';
	const name = normalizeName(raw);
	if (name === null) return 'Nama file hanya boleh berisi huruf, angka, titik, strip, garis bawah, dan / untuk folder.';
	if (name !== current && project.files.some((f) => f.name === name)) return `Sudah ada file bernama ${name}.`;
	return null;
}

/** Nama untuk file baru yang belum dipakai: `baru.dim`, `baru-2.dim`, … */
export function freshName(project: Project): string {
	const taken = new Set(project.files.map((f) => f.name));
	if (!taken.has('baru.dim')) return 'baru.dim';
	let n = 2;
	while (taken.has(`baru-${n}.dim`)) n++;
	return `baru-${n}.dim`;
}

export function fileOf(project: Project, name: string): ProjectFile | undefined {
	return project.files.find((f) => f.name === name);
}

/** Bentuk yang diterima compiler: `{ nama: isi }`. */
export function fileMap(project: Project): Record<string, string> {
	return Object.fromEntries(project.files.map((f) => [f.name, f.text]));
}

function validFiles(value: unknown): ProjectFile[] | null {
	if (!Array.isArray(value) || value.length === 0) return null;
	const files: ProjectFile[] = [];
	for (const item of value) {
		const f = item as Partial<ProjectFile> | null;
		if (typeof f?.name !== 'string' || typeof f.text !== 'string') return null;
		if (normalizeName(f.name) !== f.name || files.some((x) => x.name === f.name)) return null;
		files.push({ name: f.name, text: f.text });
	}
	return files;
}

/**
 * Project dari simpanan lokal. Simpanan versi satu file (`doc` + `fileName`) dibaca sebagai project berisi
 * satu file. Tanpa simpanan, atau kalau simpanannya rusak, hasilnya salinan `fallback`.
 */
export function loadProject(storage: Storage, fallback: Project): Project {
	let files: ProjectFile[] | null = null;
	try {
		files = validFiles(JSON.parse(storage.get('files') ?? 'null'));
	} catch {
		files = null;
	}
	if (!files) {
		const doc = storage.get('doc');
		if (doc === null) return { ...fallback, files: fallback.files.map((f) => ({ ...f })) };
		files = [{ name: normalizeName(storage.get('fileName') ?? '') ?? 'main.dim', text: doc }];
	}
	const has = (name: string | null): name is string => name !== null && files.some((f) => f.name === name);
	const entry = storage.get('entry');
	const active = storage.get('active');
	const main = has(entry) ? entry : files[0].name;
	return { files, entry: main, active: has(active) ? active : main };
}

export function saveProject(storage: Storage, project: Project): void {
	storage.set('files', JSON.stringify(project.files));
	storage.set('active', project.active);
	storage.set('entry', project.entry);
}
