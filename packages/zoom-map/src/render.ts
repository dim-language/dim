// Menghasilkan HTML peta zoom dari state (level / elemen yang terbuka / flow yang dipilih).
// Fungsi yang sama dipakai saat build dan di browser, jadi tampilan awal tidak bergantung JavaScript.

import { geometry } from './geometry';
import { layout, type Box } from './layout';
import { liftEdges, liftFlow, type DimNode, type LiftedEdge, type Tree } from './model';

const esc = (s: string) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');

const pct = (v: number, total: number) => `${((v / total) * 100).toFixed(4)}%`;

/** Ringkasan kontrak di kotak kode yang tertutup: `(id: OrderId) → Option<Order>`. */
function signature(n: DimNode): string | null {
	const c = n.code;
	if (!c) return null;
	if (c.form === 'field') return c.type;
	if (!c.params.length && !c.returns) return null;
	const params = `(${c.params.map((p) => `${p.name}: ${p.type}`).join(', ')})`;
	return c.returns ? `${params} → ${c.returns.type}` : params;
}

const VISIBILITY: Record<string, string> = { public: '+', private: '−', protected: '#', internal: '~' };

/** Baris di kartu class diagram, notasi UML: `+ save(order: &Order): Result<()>`. */
function memberLine(n: DimNode): string {
	const c = n.code;
	const name = n.name.replace(/\(\)$/, '');
	if (!c) return name;
	if (c.form === 'field') return c.type ? `${name}: ${c.type}` : name;
	const params = c.params.map((p) => `${p.name}: ${p.type}`).join(', ');
	return `${name}(${params})${c.returns ? `: ${c.returns.type}` : ''}`;
}

/** Keterangan lengkap untuk tooltip baris: tugas, flag, dan error. */
function memberTitle(n: DimNode): string {
	const c = n.code;
	const flags = c ? (['async', 'static', 'abstract'] as const).filter((f) => c[f]) : [];
	const parts = [memberLine(n)];
	if (flags.length) parts.push(flags.join(', '));
	if (c?.throws?.length) parts.push(`throws ${c.throws.map((t) => t.type).join(', ')}`);
	if (n.description) parts.push(n.description);
	return parts.join('\n');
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

function boxHtml(tree: Tree, b: Box, W: number, H: number, selectable: boolean): string {
	const n = tree.nodes.get(b.id)!;
	const style = `left:${pct(b.x, W)};top:${pct(b.y, H)};width:${pct(b.w, W)};height:${pct(b.h, H)}`;
	const id = esc(b.id);
	// Kotak yang bisa dipilih (editor) memakai <button> supaya bisa difokus dan diaktifkan dengan keyboard.
	const leaf = selectable ? 'button type="button"' : 'div';
	const leafEnd = selectable ? 'button' : 'div';

	if (b.member) {
		const c = n.code;
		const vis = c?.visibility ? VISIBILITY[c.visibility] : '';
		const cls = ['zm-member', b.divider ? 'zm-member--divider' : '', c?.static ? 'is-static' : '', c?.abstract ? 'is-abstract' : '']
			.filter(Boolean)
			.join(' ');
		const visLabel = c?.visibility ? `<span class="sr-only">${esc(c.visibility)}</span>` : '';
		return `<${leaf} class="${cls}" style="${style}" data-id="${id}" title="${esc(memberTitle(n))}"><span class="zm-vis" aria-hidden="true">${vis}</span>${visLabel}<span class="zm-sig">${esc(memberLine(n))}</span></${leafEnd}>`;
	}

	const kindLabel = n.code?.form ?? n.kind;
	const kind = `<span class="zm-kind">${esc(kindLabel)}${n.external ? ' · eksternal' : ''}</span>`;
	const name = `<span class="zm-name" title="${esc(n.name)}">${esc(n.name)}</span>`;

	if (b.card) {
		// Parameter konstruktor ditulis seperti signature, di bawah nama tipe.
		const ctor = n.code?.params.length ? `<span class="zm-tech">${esc(signature(n) ?? '')}</span>` : '';
		const abstract = n.code?.abstract ? ' is-abstract' : '';
		return `<div class="zm-card${abstract}" style="${style}" data-id="${id}" title="${esc(n.description ?? n.name)}"><button type="button" class="zm-card-head" data-toggle="${id}" aria-expanded="true" aria-label="Tutup ${esc(n.name)} (${esc(kindLabel)})">${name}${kind}${ctor}</button></div>`;
	}
	if (b.region) {
		return `<div class="zm-region" style="${style}" data-id="${id}"><button type="button" class="zm-region-head" data-toggle="${id}" aria-expanded="true" aria-label="Tutup ${esc(n.name)} (${n.kind})">${name}${kind}</button></div>`;
	}
	const detail = n.tech ?? signature(n);
	const tech = detail ? `<span class="zm-tech" title="${esc(detail)}">${esc(detail)}</span>` : '';
	const inner = `${name}${kind}${tech}`;
	if ((tree.children.get(b.id)?.length ?? 0) > 0) {
		return `<button type="button" class="zm-place zm-place--opens" style="${style}" data-id="${id}" data-toggle="${id}" aria-expanded="false" aria-label="Buka ${esc(n.name)} (${esc(kindLabel)})">${inner}<span class="zm-more" aria-hidden="true">+</span></button>`;
	}
	return `<${leaf} class="zm-place" style="${style}" data-id="${id}">${inner}</${leafEnd}>`;
}

export interface Rendered {
	stage: string;
	routes: string;
	flows: string;
	/** Indeks panah yang termasuk flow yang dipilih. */
	flowRoutes: number[];
	width: number;
	height: number;
}

export interface View {
	expanded: Set<string>;
	/** Indeks panah yang disematkan dari daftar panah. */
	pinned: number | null;
	/** Id flow yang sedang disorot. */
	flow: string | null;
}

export interface RenderOptions {
	/** Tempat dan baris kartu dirender sebagai tombol supaya bisa dipilih (dipakai editor). */
	selectable?: boolean;
}

export function render(tree: Tree, view: View, uid: string, options: RenderOptions = {}): Rendered {
	const lay = layout(tree, view.expanded);
	const W = lay.width;
	const H = lay.height;
	const byId = new Map(lay.boxes.map((b) => [b.id, b]));
	const edges = liftEdges(tree, view.expanded);
	const flow = tree.flows.find((f) => f.id === view.flow) ?? null;
	const flowSteps = flow ? liftFlow(tree, flow, edges) : [];
	const inFlow = new Set(flowSteps.map((s) => s.route));

	// Wilayah dan kartu di bawah garis; tempat dan baris di atasnya.
	const layer = (b: Box) => (b.region || b.card ? 0 : 1);
	const ordered = [...lay.boxes].sort((a, b) => layer(a) - layer(b) || a.depth - b.depth);
	const boxesHtml = ordered.map((b) => boxHtml(tree, b, W, H, options.selectable ?? false)).join('');

	// Hanya kotak solid yang dihindari; garis memang boleh melintasi batas wilayah.
	const obstacles = lay.boxes.filter((b) => !b.region && !b.card && !b.member);
	const geoms = edges.map((e) => {
		const a = byId.get(e.from);
		const b = byId.get(e.to);
		return a && b ? geometry(a, b, obstacles) : null;
	});

	const paths = edges
		.map((e, i) => {
			const g = geoms[i];
			if (!g) return '';
			const hot = view.pinned === i || inFlow.has(i);
			const cls = ['zm-edge', hot ? 'is-route' : '', e.structural ? 'zm-edge--structure' : ''].filter(Boolean).join(' ');
			return g.svg(cls, `data-route="${i}" marker-end="url(#${uid}-arrow${hot ? '-route' : ''})"`);
		})
		.join('');

	// Nomor langkah flow di tengah panahnya. Satu panah bisa memuat beberapa langkah.
	const badgeNumbers = new Map<number, number[]>();
	flowSteps.forEach((s, i) => badgeNumbers.set(s.route, [...(badgeNumbers.get(s.route) ?? []), i + 1]));
	const placed: { x: number; y: number; w: number }[] = [];
	const badges = [...badgeNumbers]
		.map(([route, nums]) => {
			const g = geoms[route];
			if (!g) return '';
			const text = nums.join(',');
			const w = 12 + text.length * 7;
			// Geser ke bawah kalau menumpuk penanda lain, supaya kedua nomor tetap terbaca.
			const at = { ...g.mid };
			while (placed.some((p) => Math.abs(p.x - at.x) < (p.w + w) / 2 + 2 && Math.abs(p.y - at.y) < 22)) at.y += 22;
			placed.push({ ...at, w });
			return `<g class="zm-step"><rect x="${(at.x - w / 2).toFixed(1)}" y="${(at.y - 10).toFixed(1)}" width="${w}" height="20" rx="3"/><text x="${at.x.toFixed(1)}" y="${(at.y + 4.5).toFixed(1)}">${text}</text></g>`;
		})
		.join('');

	const svgOpen = `<svg viewBox="0 0 ${W} ${H}" preserveAspectRatio="none" aria-hidden="true" focusable="false"`;
	const svg = `${svgOpen} class="zm-edges"><defs>${arrow(`${uid}-arrow`, 'zm-arrow')}${arrow(`${uid}-arrow-route`, 'zm-arrow zm-arrow--route')}</defs>${paths}</svg>`;
	// Nomor langkah di lapisan paling atas supaya tidak tertutup kotak atau baris kartu.
	const badgeLayer = badges ? `${svgOpen} class="zm-edges zm-badges">${badges}</svg>` : '';

	const ends = (e: LiftedEdge) =>
		`${esc(tree.nodes.get(e.from)!.name)} <span aria-hidden="true">→</span><span class="sr-only">ke</span> ${esc(tree.nodes.get(e.to)!.name)}`;

	const routes = edges.length
		? `<ol class="zm-route-list">${edges
				.map((e, i) => {
					const recursive = e.from === e.to ? 'rekursif' : '';
					const meta = [recursive, e.ops.join(', '), dataText(e), e.sources.length > 1 ? `${e.sources.length} relasi` : '']
						.filter(Boolean)
						.join(' · ');
					return `<li><button type="button" class="zm-route" data-route="${i}" aria-pressed="${view.pinned === i}"><span class="zm-route-ends">${ends(e)}</span><span class="zm-route-meta">${esc(meta)}</span></button></li>`;
				})
				.join('')}</ol>`
		: `<p class="zm-empty">Tidak ada relasi antar elemen yang terlihat di level ini. Semua relasi berada di dalam satu elemen; buka elemen itu untuk melihatnya.</p>`;

	let flows = '';
	if (tree.flows.length) {
		const buttons = tree.flows
			.map(
				(f) =>
					`<button type="button" class="zm-flow" data-flow="${esc(f.id)}" aria-pressed="${view.flow === f.id}">${esc(f.name)}<span class="zm-route-meta">${f.steps.length} step</span></button>`,
			)
			.join('');
		let detail = '';
		if (flow) {
			const hidden = flow.steps.length - flowSteps.reduce((n, s) => n + s.steps.length, 0);
			const items = flowSteps
				.map((s, i) => {
					const e = edges[s.route];
					const merged = s.steps.length > 1 ? `step ${s.steps[0]}–${s.steps[s.steps.length - 1]} digabung` : `step ${s.steps[0]}`;
					const meta = [merged, ...s.labels].join(' · ');
					return `<li><span class="zm-step-no" aria-hidden="true">${i + 1}</span><span class="zm-step-text"><span class="zm-route-ends">${ends(e)}</span><span class="zm-route-meta">${esc(meta)}</span></span></li>`;
				})
				.join('');
			const note = hidden
				? `<p class="zm-flow-note">${hidden} step tidak tampil karena relasinya berada di dalam satu elemen di level ini.</p>`
				: '';
			const desc = flow.description ? `<p class="zm-flow-note">${esc(flow.description)}</p>` : '';
			detail = `${desc}<ol class="zm-flow-steps">${items}</ol>${note}`;
		}
		flows = `<div class="zm-flow-list">${buttons}</div>${detail}`;
	}

	return { stage: `${svg}${boxesHtml}${badgeLayer}`, routes, flows, flowRoutes: [...inFlow], width: W, height: H };
}
