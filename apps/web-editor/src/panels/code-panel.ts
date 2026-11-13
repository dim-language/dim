// Panel kode: buka/tutup, lebar yang bisa digeser (mouse dan keyboard), sakelar perbarui otomatis,
// tombol "Perbarui peta", tautan dokumentasi, dan catatan penyimpanan.

import type { Storage } from '../storage';

const MIN_WIDTH = 320;
const DEFAULT_WIDTH = 432;
/** Ruang peta yang selalu disisakan di samping panel. */
const MAP_RESERVE = 240;

export interface CodePanelOptions {
	workspace: HTMLElement;
	storage: Storage;
	/** Dipanggil saat lebar atau keadaan buka/tutup berubah. */
	onLayout(): void;
	onAutoUpdate(on: boolean): void;
	onRun(): void;
}

export interface CodePanel {
	autoUpdate(): boolean;
}

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;

export function setupCodePanel(o: CodePanelOptions): CodePanel {
	const panel = $('code-panel');
	const handle = $('resize');
	const close = $<HTMLButtonElement>('code-close');
	const open = $<HTMLButtonElement>('code-open');
	const auto = $<HTMLInputElement>('auto-update');
	const runRow = $('run-row');
	const run = $<HTMLButtonElement>('run');

	// Lebar
	const maxWidth = () => Math.max(MIN_WIDTH, o.workspace.clientWidth - MAP_RESERVE);
	let width = Number(o.storage.get('panelWidth')) || DEFAULT_WIDTH;
	const setWidth = (w: number, save: boolean) => {
		width = Math.round(Math.min(Math.max(w, MIN_WIDTH), maxWidth()));
		panel.style.setProperty('--code-w', `${width}px`);
		handle.setAttribute('aria-valuenow', String(width));
		handle.setAttribute('aria-valuemin', String(MIN_WIDTH));
		handle.setAttribute('aria-valuemax', String(maxWidth()));
		handle.setAttribute('aria-valuetext', `${width} piksel`);
		if (save) o.storage.set('panelWidth', String(width));
		o.onLayout();
	};
	setWidth(width, false);
	window.addEventListener('resize', () => setWidth(width, false));

	handle.addEventListener('pointerdown', (ev) => {
		ev.preventDefault();
		handle.setPointerCapture(ev.pointerId);
		const left = panel.getBoundingClientRect().left;
		const move = (e: PointerEvent) => setWidth(e.clientX - left, false);
		const up = () => {
			handle.removeEventListener('pointermove', move);
			handle.removeEventListener('pointerup', up);
			handle.removeEventListener('pointercancel', up);
			setWidth(width, true);
		};
		handle.addEventListener('pointermove', move);
		handle.addEventListener('pointerup', up);
		handle.addEventListener('pointercancel', up);
	});
	handle.addEventListener('keydown', (ev) => {
		const step = ev.shiftKey ? 64 : 16;
		if (ev.key === 'ArrowLeft') setWidth(width - step, true);
		else if (ev.key === 'ArrowRight') setWidth(width + step, true);
		else if (ev.key === 'Home') setWidth(MIN_WIDTH, true);
		else if (ev.key === 'End') setWidth(maxWidth(), true);
		else return;
		ev.preventDefault();
	});

	// Buka/tutup
	const setOpen = (on: boolean) => {
		o.workspace.dataset.code = on ? 'open' : 'closed';
		open.hidden = on;
		o.onLayout();
	};
	close.addEventListener('click', () => {
		setOpen(false);
		open.focus();
	});
	open.addEventListener('click', () => {
		setOpen(true);
		close.focus();
	});
	setOpen(true);

	// Perbarui otomatis
	auto.checked = o.storage.get('autoUpdate') !== 'false';
	const syncAuto = () => {
		runRow.hidden = auto.checked;
		o.storage.set('autoUpdate', String(auto.checked));
	};
	syncAuto();
	auto.addEventListener('change', () => {
		syncAuto();
		o.onAutoUpdate(auto.checked);
	});
	run.addEventListener('click', () => o.onRun());
	const mac = /Mac|iPhone|iPad/.test(navigator.platform);
	$('run-hint').textContent = mac ? 'atau Cmd+Enter di editor' : 'atau Ctrl+Enter di editor';

	// Tautan dokumentasi hanya tampil kalau alamatnya diisi; tidak boleh ada tautan mati.
	const docsUrl = import.meta.env.VITE_DOCS_URL?.trim();
	const docs = $<HTMLAnchorElement>('docs-link');
	if (docsUrl) {
		docs.href = docsUrl;
		docs.hidden = false;
	}

	// Penyimpanan tidak tersedia: beri tahu sekali per halaman.
	if (!o.storage.available) {
		const note = $('storage-note');
		note.hidden = false;
		$('storage-note-close').addEventListener('click', () => {
			note.hidden = true;
		});
	}

	return { autoUpdate: () => auto.checked };
}
