// Instance CodeMirror 6: highlight, nomor baris, riwayat, keymap, dan diagnostik dari compiler.

import { defaultKeymap, history, historyKeymap } from '@codemirror/commands';
import { bracketMatching, indentOnInput, indentUnit } from '@codemirror/language';
import { setDiagnostics, type Diagnostic as CmDiagnostic } from '@codemirror/lint';
import { EditorSelection, EditorState } from '@codemirror/state';
import { drawSelection, EditorView, highlightActiveLineGutter, keymap, lineNumbers } from '@codemirror/view';
import type { Diagnostic } from '../compiler';
import { lineColToOffset } from '../positions';
import { dimLanguage } from './language';
import { dimTheme } from './theme';

export interface EditorOptions {
	parent: HTMLElement;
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
	setText(text: string): void;
	/** Pindahkan kursor ke baris/kolom compiler dan gulung ke sana. Fokus hanya kalau diminta. */
	moveTo(line: number, col: number, focus: boolean): void;
	showDiagnostics(diagnostics: Diagnostic[]): void;
}

export function createEditor(options: EditorOptions): Editor {
	const view = new EditorView({
		parent: options.parent,
		state: EditorState.create({
			doc: options.doc,
			extensions: [
				lineNumbers(),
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
		}),
	});

	return {
		view,
		getText: () => view.state.doc.toString(),
		setText(text) {
			view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: text }, selection: EditorSelection.cursor(0) });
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
