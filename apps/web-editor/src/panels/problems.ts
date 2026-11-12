// Daftar masalah di bawah panel kode: jenis (teks, bukan warna saja), kode, pesan, lokasi.

import type { Diagnostic } from '../compiler';

const SEVERITY = { error: 'Error', warning: 'Peringatan' } as const;

export function renderProblems(list: HTMLElement, diagnostics: Diagnostic[] | null, onPick: (d: Diagnostic) => void): void {
	list.replaceChildren();
	if (diagnostics === null) {
		list.append(item('problem-none', 'Menunggu compiler.'));
		return;
	}
	if (diagnostics.length === 0) {
		list.append(item('problem-none', 'Tidak ada masalah.'));
		return;
	}
	for (const d of diagnostics) {
		const button = document.createElement('button');
		button.type = 'button';
		button.className = `problem problem--${d.severity}`;
		button.append(
			span('problem-sev', SEVERITY[d.severity]),
			span('problem-code', d.code),
			message(d.message),
			span('problem-loc', `baris ${d.line}, kolom ${d.col}`),
		);
		button.addEventListener('click', () => onPick(d));
		const li = document.createElement('li');
		li.append(button);
		list.append(li);
	}
}

/** Pesan compiler menandai kode dengan backtick (`shop.api`); di sini ditampilkan sebagai <code>. */
function message(text: string): HTMLSpanElement {
	const s = span('problem-msg', '');
	text.split(/(`[^`]+`)/).forEach((part) => {
		if (part.startsWith('`') && part.endsWith('`') && part.length > 2) {
			s.append(Object.assign(document.createElement('code'), { textContent: part.slice(1, -1) }));
		} else if (part) s.append(part);
	});
	return s;
}

function span(cls: string, text: string): HTMLSpanElement {
	const s = document.createElement('span');
	s.className = cls;
	s.textContent = text;
	return s;
}

function item(cls: string, text: string): HTMLLIElement {
	const li = document.createElement('li');
	li.className = cls;
	li.textContent = text;
	return li;
}
