// Aksi aplikasi di kepala panel Rincian: "Unduh" untuk file yang sedang dibuka, dan menu "Lainnya"
// berisi "Muat contoh" (dengan konfirmasi) dan pemilih tema.

import type { Storage } from '../storage';

export interface TopbarOptions {
	storage: Storage;
	/** Nama dan isi file yang sedang dibuka, untuk diunduh. */
	activeFile(): { name: string; text: string };
	/** Project hanya berisi file kosong, jadi contoh boleh dimuat tanpa konfirmasi. */
	isBlank(): boolean;
	/** Ganti semua file dengan contoh. */
	loadExample(): void;
}

export interface Topbar {
	/** Muat contoh; minta konfirmasi dulu kalau ada isi yang akan tertimpa. */
	requestExample(): void;
}

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;

/** Nama file yang aman untuk diunduh, selalu berakhiran .dim. */
export function downloadName(raw: string): string {
	const base = raw
		.trim()
		.replace(/[\\/:*?"<>|]+/g, '-')
		.replace(/\.dim$/i, '');
	return `${base || 'main'}.dim`;
}

export function setupTopbar(o: TopbarOptions): Topbar {
	// Unduh
	$('download').addEventListener('click', () => {
		const file = o.activeFile();
		const url = URL.createObjectURL(new Blob([file.text], { type: 'text/plain;charset=utf-8' }));
		const a = document.createElement('a');
		a.href = url;
		a.download = downloadName(file.name);
		document.body.append(a);
		a.click();
		a.remove();
		setTimeout(() => URL.revokeObjectURL(url), 0);
	});

	// Muat contoh
	const dialog = $<HTMLDialogElement>('confirm-example');
	const trigger = $<HTMLButtonElement>('load-example');
	const requestExample = () => {
		if (o.isBlank()) {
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
	const themes = [...document.querySelectorAll<HTMLButtonElement>('[data-theme-value]')];
	const setTheme = (value: string, save: boolean) => {
		const root = document.documentElement;
		if (value === 'light' || value === 'dark') root.dataset.theme = value;
		else delete root.dataset.theme;
		for (const b of themes) b.setAttribute('aria-checked', String(b.dataset.themeValue === value));
		if (save) o.storage.set('theme', value);
	};
	const saved = o.storage.get('theme');
	setTheme(saved === 'light' || saved === 'dark' ? saved : 'auto', false);
	for (const b of themes) b.addEventListener('click', () => setTheme(b.dataset.themeValue!, true));

	return { requestExample };
}
