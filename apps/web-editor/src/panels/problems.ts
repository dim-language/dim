// Masalah dari compiler: ringkasan di bilah status, dan daftarnya (jenis sebagai teks, kode, pesan, lokasi).

import type { Diagnostic } from '../compiler';

const SEVERITY = { error: 'Error', warning: 'Peringatan' } as const;

export interface ProblemSummary {
	text: string;
	state: 'waiting' | 'ok' | 'problems';
}

/** Ringkasan satu baris untuk bilah status. `null`: compiler belum pernah jalan. */
export function problemSummary(diagnostics: Diagnostic[] | null): ProblemSummary {
	if (diagnostics === null) return { text: 'Menunggu compiler.', state: 'waiting' };
	const errors = diagnostics.filter((d) => d.severity === 'error').length;
	const warnings = diagnostics.length - errors;
	if (errors + warnings === 0) return { text: 'Tidak ada masalah', state: 'ok' };
	const parts: string[] = [];
	if (errors) parts.push(`${errors} error`);
	if (warnings) parts.push(`${warnings} peringatan`);
	return { text: parts.join(', '), state: 'problems' };
}

/** `showFile`: sertakan nama file di lokasi; dipakai kalau project punya lebih dari satu file. */
export function renderProblems(
	list: HTMLElement,
	diagnostics: Diagnostic[] | null,
	onPick: (d: Diagnostic) => void,
	showFile = false,
): void {
	list.replaceChildren();
	for (const d of diagnostics ?? []) {
		const button = document.createElement('button');
		button.type = 'button';
		button.className = `problem problem--${d.severity}`;
		button.append(
			span('problem-sev', SEVERITY[d.severity]),
			span('problem-code', d.code),
			message(d.message),
			span('problem-loc', `${showFile ? `${d.file}, ` : ''}baris ${d.line}, kolom ${d.col}`),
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
