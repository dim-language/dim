// Posisi compiler ↔ posisi CodeMirror. Compiler menghitung kolom per karakter Unicode (mulai dari 1),
// CodeMirror memakai offset UTF-16. Emoji dan karakter di luar BMP berbeda panjang di keduanya.

import type { Text } from '@codemirror/state';
import type { DimModel, DimSpan } from '@dim/zoom-map';

export interface LineCol {
	line: number;
	col: number;
}

/** Offset UTF-16 untuk baris/kolom compiler. Nilai di luar dokumen dijepit ke batasnya. */
export function lineColToOffset(doc: Text, line: number, col: number): number {
	if (line < 1) return 0;
	if (line > doc.lines) return doc.length;
	const l = doc.line(line);
	let offset = 0;
	let chars = 1;
	for (const ch of l.text) {
		if (chars >= col) break;
		offset += ch.length;
		chars++;
	}
	return l.from + offset;
}

/** Baris/kolom compiler untuk offset UTF-16. */
export function offsetToLineCol(doc: Text, offset: number): LineCol {
	const l = doc.lineAt(Math.max(0, Math.min(offset, doc.length)));
	const before = l.text.slice(0, offset - l.from);
	let col = 1;
	for (const _ of before) col++;
	return { line: l.number, col };
}

const before = (a: LineCol, b: LineCol) => a.line < b.line || (a.line === b.line && a.col < b.col);

/** Apakah posisi ada di dalam span. Akhir span ikut dihitung supaya kursor tepat setelah `}` masih di elemennya. */
export function spanContains(span: DimSpan, at: LineCol): boolean {
	return !before(at, { line: span.line, col: span.col }) && !before({ line: span.endLine, col: span.endCol }, at);
}

/** Id elemen terdalam di `file` yang span-nya memuat posisi, atau null. */
export function nodeAt(model: DimModel, at: LineCol, file: string): string | null {
	let best: { id: string; span: DimSpan } | null = null;
	for (const n of model.nodes) {
		if (!n.span || n.span.file !== file || !spanContains(n.span, at)) continue;
		// Elemen bersarang selalu mulai setelah induknya, jadi yang mulai paling akhir adalah yang terdalam.
		if (!best || before({ line: best.span.line, col: best.span.col }, { line: n.span.line, col: n.span.col })) {
			best = { id: n.id, span: n.span };
		}
	}
	return best?.id ?? null;
}
