// Keterangan di tengah kanvas untuk keadaan tanpa peta, dan catatan "peta usang" di atasnya.

export type CanvasState =
	| { kind: 'loading' }
	| { kind: 'failed'; reason: string }
	| { kind: 'empty'; blank: boolean }
	| { kind: 'no-model'; errors: number }
	| { kind: 'map' };

export interface CanvasStateActions {
	reload(): void;
	loadExample(): void;
}

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;

export function createCanvasState(actions: CanvasStateActions) {
	const box = $('canvas-state');
	const text = $('canvas-state-text');
	const action = $<HTMLButtonElement>('canvas-state-action');
	const stale = $('stale-note');
	let onAction: (() => void) | null = null;
	action.addEventListener('click', () => onAction?.());

	const setAction = (label: string | null, fn: (() => void) | null) => {
		action.hidden = label === null;
		action.textContent = label ?? '';
		onAction = fn;
	};

	return {
		show(state: CanvasState) {
			box.hidden = state.kind === 'map';
			switch (state.kind) {
				case 'loading':
					text.textContent = 'Memuat compiler dim…';
					setAction(null, null);
					break;
				case 'failed':
					text.textContent = `Compiler dim gagal dimuat: ${state.reason}. Peta belum bisa dibuat, tapi kode tetap bisa ditulis.`;
					setAction('Muat ulang halaman', actions.reload);
					break;
				case 'empty':
					text.replaceChildren(
						state.blank ? 'Dokumen masih kosong. ' : 'Belum ada elemen di dokumen. ',
						'Mulai dengan menulis ',
						Object.assign(document.createElement('code'), { textContent: 'system toko "Toko";' }),
						' di panel Kode, atau muat contoh.',
					);
					setAction('Muat contoh', actions.loadExample);
					break;
				case 'no-model':
					text.textContent = `Peta muncul setelah ${state.errors} error di kode diperbaiki. Lihat daftar Masalah di panel Kode.`;
					setAction(null, null);
					break;
				case 'map':
					break;
			}
		},
		/** `errors` > 0: peta menahan model valid terakhir. */
		stale(errors: number) {
			stale.hidden = errors === 0;
			stale.textContent = `Peta menampilkan versi valid terakhir. Perbaiki ${errors} error untuk memperbarui.`;
		},
	};
}
