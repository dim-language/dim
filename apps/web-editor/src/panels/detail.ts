// Rincian elemen terpilih: tempat `description` dan kontrak kode ditampilkan utuh.
// Kotak di peta berukuran tetap, jadi teks panjang tidak muat di sana.

import type { DimNode } from '@dim/zoom-map';

const el = <K extends keyof HTMLElementTagNameMap>(tag: K, cls: string, text?: string) => {
	const node = document.createElement(tag);
	node.className = cls;
	if (text !== undefined) node.textContent = text;
	return node;
};

/** Satu baris "istilah: nilai" dengan keterangan opsional di bawahnya. */
function row(list: HTMLElement, term: string, value: string, note?: string | null) {
	list.append(el('dt', 'detail-term', term));
	const dd = el('dd', 'detail-value');
	dd.append(el('code', 'detail-code', value));
	if (note) dd.append(el('span', 'detail-note', note));
	list.append(dd);
}

export function renderDetail(root: HTMLElement, node: DimNode | null): void {
	root.replaceChildren();
	if (!node) {
		root.append(el('p', 'detail-empty', 'Klik kotak di peta, atau taruh kursor di dalam sebuah elemen, untuk melihat rinciannya.'));
		return;
	}

	const c = node.code ?? null;
	const kind = `${c?.form ?? node.kind}${node.external ? ' · eksternal' : ''}`;
	const head = el('p', 'detail-head');
	head.append(el('span', 'detail-name', node.name), el('span', 'detail-kind', kind));
	root.append(head, el('p', 'detail-id', node.id));

	root.append(
		node.description
			? el('p', 'detail-description', node.description)
			: el('p', 'detail-empty', 'Elemen ini belum punya description.'),
	);

	const list = el('dl', 'detail-list');
	if (node.tech) row(list, 'tech', node.tech);
	if (c) {
		const flags = [c.visibility, c.static && 'static', c.abstract && 'abstract', c.async && 'async'].filter(Boolean);
		if (flags.length) row(list, 'sifat', flags.join(', '));
		if (c.type) row(list, 'type', c.type);
		for (const p of c.params) row(list, 'param', `${p.name}: ${p.type}`, p.description);
		if (c.returns) row(list, 'returns', c.returns.type, c.returns.description);
		for (const t of c.throws ?? []) row(list, 'throws', t.type, t.description);
	}
	if (list.childElementCount) root.append(list);
}
