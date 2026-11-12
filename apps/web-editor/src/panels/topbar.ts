// Bilah atas: nama file, "Muat contoh" (dengan konfirmasi), "Unduh .dim", dan pemilih tema.

import type { Storage } from '../storage';

export interface TopbarOptions {
	storage: Storage;
	getText(): string;
	/** Ganti isi editor dengan contoh. */
	loadExample(): void;
}

export interface Topbar {
	/** Muat contoh; minta konfirmasi dulu kalau dokumen tidak kosong. */
	requestExample(): void;
}

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const DEFAULT_NAME = 'main.dim';

/** Nama file yang aman untuk diunduh, selalu berakhiran .dim. */
export function downloadName(raw: string): string {
	const base = raw
		.trim()
		.replace(/[\\/:*?"<>|]+/g, '-')
		.replace(/\.dim$/i, '');
	return `${base || 'main'}.dim`;
}

export function setupTopbar(o: TopbarOptions): Topbar {
	// Nama file
	const name = $<HTMLInputElement>('file-name');
	name.value = o.storage.get('fileName') ?? DEFAULT_NAME;
	name.addEventListener('input', () => o.storage.set('fileName', name.value));

	// Unduh
	$('download').addEventListener('click', () => {
		const url = URL.createObjectURL(new Blob([o.getText()], { type: 'text/plain;charset=utf-8' }));
		const a = document.createElement('a');
		a.href = url;
		a.download = downloadName(name.value);
		document.body.append(a);
		a.click();
		a.remove();
		setTimeout(() => URL.revokeObjectURL(url), 0);
	});

	// Muat contoh
	const dialog = $<HTMLDialogElement>('confirm-example');
	const trigger = $<HTMLButtonElement>('load-example');
	const requestExample = () => {
		if (o.getText().trim() === '') {
			o.loadExample();
			return;
		}
		dialog.returnValue = '';
		dialog.showModal();
	};
	trigger.addEventListener('click', requestExample);
	dialog.addEventListener('close', () => {
		if (dialog.returnValue === 'ok') o.loadExample();
	});

	// Tema: otomatis mengikuti prefers-color-scheme.
	const theme = $<HTMLSelectElement>('theme');
	const saved = o.storage.get('theme');
	theme.value = saved === 'light' || saved === 'dark' ? saved : 'auto';
	theme.addEventListener('change', () => {
		const root = document.documentElement;
		if (theme.value === 'auto') delete root.dataset.theme;
		else root.dataset.theme = theme.value;
		o.storage.set('theme', theme.value);
	});

	return { requestExample };
}
