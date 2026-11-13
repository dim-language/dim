// Instance CodeMirror 6: highlight, nomor baris, riwayat, keymap, dan diagnostik dari compiler.
// Tiap file punya EditorState sendiri, jadi riwayat undo dan posisi kursor tidak tercampur antar file.

import { defaultKeymap, history, historyKeymap } from '@codemirror/commands';
import { bracketMatching, indentOnInput, indentUnit } from '@codemirror/language';
import { setDiagnostics, type Diagnostic as CmDiagnostic } from '@codemirror/lint';
import { EditorSelection, EditorState } from '@codemirror/state';
import { drawSelection, EditorView, highlightActiveLine, highlightActiveLineGutter, keymap, lineNumbers } from '@codemirror/view';
import type { Diagnostic } from '../compiler';
import { lineColToOffset } from '../positions';
import { dimLanguage } from './language';
import { dimTheme } from './theme';

export interface EditorOptions {
	parent: HTMLElement;
	/** File yang dibuka pertama kali. */
	name: string;
	doc: string;
	/** Dipanggil setiap isi berubah. */
	onChange(text: string): void;
	/** Dipanggil saat posisi kursor berubah (offset UTF-16). */
	onCursor(offset: number): void;
	/** Ctrl/Cmd+Enter. */
	onRun(): void;
}

export interface Editor {
	view: EditorView;
	getText(): string;
	/** Tampilkan file `name`. `text` hanya dipakai kalau file itu belum pernah dibuka. */
	open(name: string, text: string): void;
	rename(from: string, to: string): void;
	/** Lupakan riwayat satu file (dihapus), atau semua file kalau `name` tidak diisi. */
	forget(name?: string): void;
	/** Pindahkan kursor ke baris/kolom compiler dan gulung ke sana. Fokus hanya kalau diminta. */
	moveTo(line: number, col: number, focus: boolean): void;
	showDiagnostics(diagnostics: Diagnostic[]): void;
}

export function createEditor(options: EditorOptions): Editor {
	const makeState = (doc: string) =>
		EditorState.create({
			doc,
			extensions: [
				lineNumbers(),
				highlightActiveLine(),
				highlightActiveLineGutter(),
				history(),
				drawSelection(),
				indentOnInput(),
				bracketMatching(),
				indentUnit.of('  '),
				// Baris panjang dibungkus, sama dengan blok kode docs, supaya panel sempit tidak perlu digeser.
				EditorView.lineWrapping,
				dimLanguage,
				dimTheme,
				// Tab sengaja tidak dipakai untuk indentasi supaya fokus keyboard bisa keluar dari editor.
				keymap.of([
					{
						key: 'Mod-Enter',
						preventDefault: true,
						run: () => {
							options.onRun();
							return true;
						},
					},
					...defaultKeymap,
					...historyKeymap,
				]),
				EditorView.contentAttributes.of({ 'aria-label': 'Kode dim' }),
				EditorView.updateListener.of((u) => {
					if (u.docChanged) options.onChange(u.state.doc.toString());
					if (u.docChanged || u.selectionSet) options.onCursor(u.state.selection.main.head);
				}),
			],
		});

	const view = new EditorView({ parent: options.parent, state: makeState(options.doc) });
	/** State file yang sedang tidak tampil. */
	const parked = new Map<string, EditorState>();
	let current = options.name;

	return {
		view,
		getText: () => view.state.doc.toString(),
		open(name, text) {
			if (name === current) return;
			if (current !== '') parked.set(current, view.state);
			current = name;
			view.setState(parked.get(name) ?? makeState(text));
			parked.delete(name);
			// setState tidak mengubah posisi gulir; tanpa ini file baru tampil di posisi gulir file sebelumnya.
			view.dispatch({ effects: EditorView.scrollIntoView(view.state.selection.main.head, { y: 'center' }) });
		},
		rename(from, to) {
			if (current === from) current = to;
			const state = parked.get(from);
			if (state) {
				parked.delete(from);
				parked.set(to, state);
			}
		},
		forget(name) {
			if (name === undefined) {
				parked.clear();
				// Nama kosong berarti tidak ada file yang tampil: `open` berikutnya selalu membuat state baru.
				current = '';
			} else parked.delete(name);
		},
		moveTo(line, col, focus) {
			const pos = lineColToOffset(view.state.doc, line, col);
			view.dispatch({ selection: EditorSelection.cursor(pos), effects: EditorView.scrollIntoView(pos, { y: 'center' }) });
			if (focus) view.focus();
		},
		showDiagnostics(diagnostics) {
			const doc = view.state.doc;
			const items: CmDiagnostic[] = diagnostics.map((d) => {
				const from = lineColToOffset(doc, d.line, d.col);
				let to = lineColToOffset(doc, d.endLine, d.endCol);
				// Rentang kosong (mis. akhir file) tetap diberi satu karakter supaya garis bawahnya terlihat.
				if (to <= from) to = Math.min(from + 1, doc.length);
				return { from: Math.min(from, to), to, severity: d.severity, message: `${d.code}: ${d.message}` };
			});
			view.dispatch(setDiagnostics(view.state, items));
		},
	};
}
