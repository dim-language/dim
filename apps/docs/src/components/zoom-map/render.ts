// Menghasilkan HTML peta zoom dari state (level / elemen yang terbuka).
// Fungsi yang sama dipakai saat build dan di browser, jadi tampilan awal tidak bergantung JavaScript.

import { borderPoint, layout, liftEdges, type LiftedEdge, type Tree } from './model';

const esc = (s: string) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');

const pct = (v: number, total: number) => `${((v / total) * 100).toFixed(4)}%`;

const KIND_LABEL: Record<string, string> = {
	person: 'person',
	system: 'system',
	container: 'container',
	component: 'component',
	code: 'code',
};

/** Ringkasan kontrak untuk baris kecil di kotak kode: `(id: OrderId) → Option<Order>`. */
function signature(n: { code?: { form: string | null; type: string | null; params: { name: string; type: string }[]; returns: { type: string } | null } | null }): string | null {
	const c = n.code;
	if (!c) return null;
	if (c.form === 'field') return c.type;
	if (!c.params.length && !c.returns) return null;
	const params = `(${c.params.map((p) => `${p.name}: ${p.type}`).join(', ')})`;
	return c.returns ? `${params} → ${c.returns.type}` : params;
}

function dataText(e: LiftedEdge): string {
	const push = e.data.find((d) => d.dir === 'push');
	const pull = e.data.find((d) => d.dir === 'pull');
	const fmt = (d: { payload: string[] }) => (d.payload.length ? d.payload.join(', ') : 'data');
	const parts: string[] = [];
	if (push) parts.push(`kirim ${fmt(push)}`);
	if (pull) parts.push(`ambil ${fmt(pull)}`);
	return parts.join(' · ');
}

const arrow = (id: string, cls: string) =>
	`<marker id="${id}" class="${cls}" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="8" markerHeight="8" markerUnits="userSpaceOnUse" orient="auto-start-reverse"><path d="M0,0 L10,5 L0,10 z"/></marker>`;

export interface Rendered {
	stage: string;
	routes: string;
	width: number;
	height: number;
}

export function render(tree: Tree, expanded: Set<string>, pinned: number | null, uid: string): Rendered {
	const lay = layout(tree, expanded);
	const W = lay.width;
	const H = lay.height;
	const byId = new Map(lay.boxes.map((b) => [b.id, b]));
	const edges = liftEdges(tree, expanded);

	// Wilayah digambar dulu (di bawah), tempat di atasnya.
	const ordered = [...lay.boxes].sort((a, b) => Number(b.region) - Number(a.region) || a.depth - b.depth);
	const boxesHtml = ordered
		.map((b) => {
			const n = tree.nodes.get(b.id)!;
			const style = `left:${pct(b.x, W)};top:${pct(b.y, H)};width:${pct(b.w, W)};height:${pct(b.h, H)}`;
			const kindLabel = n.code?.form ?? KIND_LABEL[n.kind];
			const kind = `<span class="zm-kind">${esc(kindLabel)}${n.external ? ' · eksternal' : ''}</span>`;
			const name = `<span class="zm-name" title="${esc(n.name)}">${esc(n.name)}</span>`;
			const expandable = (tree.children.get(b.id)?.length ?? 0) > 0;
			if (b.region) {
				return `<div class="zm-region" style="${style}" data-id="${esc(b.id)}"><button type="button" class="zm-region-head" data-toggle="${esc(b.id)}" aria-expanded="true" aria-label="Tutup ${esc(n.name)} (${n.kind})">${name}${kind}</button></div>`;
			}
			const detail = n.tech ?? signature(n);
			const tech = detail ? `<span class="zm-tech" title="${esc(detail)}">${esc(detail)}</span>` : '';
			const inner = `${name}${kind}${tech}`;
			if (expandable) {
				return `<button type="button" class="zm-place zm-place--opens" style="${style}" data-id="${esc(b.id)}" data-toggle="${esc(b.id)}" aria-expanded="false" aria-label="Buka ${esc(n.name)} (${n.kind})">${inner}<span class="zm-more" aria-hidden="true">+</span></button>`;
			}
			return `<div class="zm-place" style="${style}" data-id="${esc(b.id)}">${inner}</div>`;
		})
		.join('');

	const paths = edges
		.map((e, i) => {
			const a = byId.get(e.from);
			const b = byId.get(e.to);
			if (!a || !b) return '';
			const route = pinned === i;
			const cls = ['zm-edge', route ? 'is-route' : '', e.structural ? 'zm-edge--structure' : ''].filter(Boolean).join(' ');
			const marker = route ? `${uid}-arrow-route` : `${uid}-arrow`;
			if (e.from === e.to) {
				// Rekursi: loop dari sisi atas kembali ke sisi kanan kotak.
				const x1 = a.x + a.w - 34;
				const y1 = a.y;
				const x2 = a.x + a.w;
				const y2 = a.y + 18;
				return `<path class="${cls}" data-route="${i}" fill="none" d="M${x1},${y1} C${x1},${y1 - 26} ${x2 + 26},${y2} ${x2},${y2}" marker-end="url(#${marker})"/>`;
			}
			const p1 = borderPoint(a, b.x + b.w / 2, b.y + b.h / 2);
			const p2 = borderPoint(b, a.x + a.w / 2, a.y + a.h / 2);
			return `<line class="${cls}" data-route="${i}" x1="${p1.x.toFixed(1)}" y1="${p1.y.toFixed(1)}" x2="${p2.x.toFixed(1)}" y2="${p2.y.toFixed(1)}" marker-end="url(#${marker})"/>`;
		})
		.join('');

	const svg = `<svg class="zm-edges" viewBox="0 0 ${W} ${H}" preserveAspectRatio="none" aria-hidden="true" focusable="false"><defs>${arrow(`${uid}-arrow`, 'zm-arrow')}${arrow(`${uid}-arrow-route`, 'zm-arrow zm-arrow--route')}</defs>${paths}</svg>`;

	const routes = edges.length
		? `<ol class="zm-route-list">${edges
				.map((e, i) => {
					const from = tree.nodes.get(e.from)!.name;
					const to = tree.nodes.get(e.to)!.name;
					const recursive = e.from === e.to ? 'rekursif' : '';
					const meta = [recursive, e.ops.join(', '), dataText(e), e.sources.length > 1 ? `${e.sources.length} relasi` : '']
						.filter(Boolean)
						.join(' · ');
					return `<li><button type="button" class="zm-route" data-route="${i}" aria-pressed="${pinned === i}"><span class="zm-route-ends">${esc(from)} <span aria-hidden="true">→</span><span class="sr-only">ke</span> ${esc(to)}</span><span class="zm-route-meta">${esc(meta)}</span></button></li>`;
				})
				.join('')}</ol>`
		: `<p class="zm-empty">Tidak ada relasi antar elemen yang terlihat di level ini. Semua relasi berada di dalam satu elemen; buka elemen itu untuk melihatnya.</p>`;

	const stage = `${svg}${boxesHtml}`;
	return { stage, routes, width: W, height: H };
}
