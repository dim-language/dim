// Daftar file di panel kode: tab per file, tombol file baru, dan menu aksi (ganti nama, jadikan utama, hapus dengan konfirmasi).
// Modul ini hanya tampilan; perubahan project dilakukan pemanggil lewat callback.

import { nameError, normalizeName, type Project } from '../project';

export interface FilesOptions {
	project(): Project;
	/** File yang ikut dimuat pada kompilasi terakhir, atau `null` kalau compiler belum pernah jalan. */
	loaded(): string[] | null;
	onOpen(name: string): void;
	onNew(): void;
	onRename(from: string, to: string): void;
	onEntry(name: string): void;
	onDelete(name: string): void;
}

export interface Files {
	render(): void;
	/** Tampilkan kolom nama untuk file yang sedang dibuka, fokus di sana, dan pilih isinya. */
	editName(): void;
}

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;

export function setupFiles(o: FilesOptions): Files {
	const list = $('file-list');
	const row = $('file-row');
	const name = $<HTMLInputElement>('file-name');
	const error = $('file-error');
	const note = $('file-note');
	const entry = $<HTMLButtonElement>('file-entry');
	const remove = $<HTMLButtonElement>('file-delete');
	const dialog = $<HTMLDialogElement>('confirm-delete');

	const setError = (text: string | null) => {
		error.hidden = text === null;
		error.textContent = text ?? '';
		if (text === null) name.removeAttribute('aria-invalid');
		else name.setAttribute('aria-invalid', 'true');
	};

	function render() {
		const p = o.project();
		const loaded = o.loaded();
		list.replaceChildren();
		for (const f of p.files) {
			const tab = document.createElement('button');
			tab.type = 'button';
			tab.className = 'file-tab';
			tab.setAttribute('aria-current', String(f.name === p.active));
			const isEntry = f.name === p.entry;
			const unused = !isEntry && loaded !== null && !loaded.includes(f.name);
			// File utama ditandai titik, file yang tidak dimuat diredupkan; keduanya juga ditulis sebagai teks
			// untuk pembaca layar dan tooltip, jadi tanda itu tidak hanya bergantung pada warna.
			if (isEntry) tab.append(Object.assign(document.createElement('span'), { className: 'file-dot' }));
			tab.append(Object.assign(document.createElement('span'), { className: 'file-tab-name', textContent: f.name }));
			const tag = isEntry ? 'utama' : unused ? 'tidak dimuat' : null;
			if (tag) tab.append(' ', Object.assign(document.createElement('span'), { className: 'sr-only', textContent: tag }));
			tab.classList.toggle('is-unused', unused);
			tab.title = isEntry ? 'File utama: peta dibuat dari file ini' : unused ? 'Tidak di-import dari file utama' : '';
			tab.addEventListener('click', () => o.onOpen(f.name));
			tab.addEventListener('dblclick', () => startRename());
			const li = document.createElement('li');
			li.append(tab);
			list.append(li);
			if (f.name === p.active) tab.scrollIntoView({ block: 'nearest', inline: 'nearest' });
		}

		// Kolom nama yang sedang diketik tidak ditimpa selama file aktifnya sama.
		if (name.dataset.file !== p.active) {
			name.dataset.file = p.active;
			name.value = p.active;
			setError(null);
		}
		entry.hidden = p.active === p.entry;
		remove.hidden = p.files.length < 2;

		const unused = loaded !== null && !loaded.includes(p.active);
		note.hidden = !unused;
		if (unused) {
			note.textContent = `File ini tidak di-import dari file utama (${p.entry}), jadi isinya tidak ikut ke peta. Pakai Jadikan utama di menu Aksi file untuk melihat peta dari file ini.`;
		}
	}

	// Kolom nama hanya tampil selama nama sedang diganti.
	function startRename() {
		row.hidden = false;
		name.value = o.project().active;
		setError(null);
		name.focus();
		name.select();
	}
	const endRename = () => {
		row.hidden = true;
		setError(null);
	};

	$('file-new').addEventListener('click', () => o.onNew());
	$('file-rename').addEventListener('click', () => startRename());

	name.addEventListener('change', () => {
		const p = o.project();
		const problem = nameError(p, name.value, p.active);
		setError(problem);
		if (problem) return;
		const next = normalizeName(name.value)!;
		name.value = next;
		if (next !== p.active) {
			name.dataset.file = next;
			o.onRename(p.active, next);
		}
		endRename();
	});
	name.addEventListener('keydown', (ev) => {
		if (ev.key !== 'Escape') return;
		name.value = o.project().active;
		endRename();
	});
	// Fokus pindah tanpa mengubah nama: kolom ditutup. Nama yang ditolak tetap tampil bersama pesannya.
	name.addEventListener('blur', () => {
		if (error.hidden) endRename();
	});

	entry.addEventListener('click', () => o.onEntry(o.project().active));

	remove.addEventListener('click', () => {
		const p = o.project();
		const file = p.files.find((f) => f.name === p.active)!;
		if (file.text.trim() === '') {
			o.onDelete(file.name);
			return;
		}
		$('confirm-delete-title').textContent = `Hapus ${file.name}?`;
		dialog.dataset.file = file.name;
		dialog.returnValue = '';
		dialog.showModal();
	});
	dialog.addEventListener('close', () => {
		if (dialog.returnValue === 'ok' && dialog.dataset.file) o.onDelete(dialog.dataset.file);
	});

	return {
		render,
		editName: startRename,
	};
}
