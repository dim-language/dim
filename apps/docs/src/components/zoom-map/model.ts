// Logika peta zoom: membaca output JSON parser dim, menghitung lifting dan aggregasi
// (spesifikasi §10), lalu menyusun layout kotak. Dipakai saat build (render awal) dan di browser.

export interface DimCode {
	form: string | null;
	visibility?: string | null;
	static?: boolean;
	abstract?: boolean;
	async?: boolean;
	type: string | null;
	params: { name: string; type: string; description: string | null }[];
	returns: { type: string; description: string | null } | null;
	throws?: { type: string; description: string | null }[];
}

export interface DimNode {
	id: string;
	kind: 'person' | 'system' | 'container' | 'component' | 'code';
	name: string;
	parent: string | null;
	description?: string | null;
	tech: string | null;
	external: boolean;
	code?: DimCode | null;
}

export interface DimEdge {
	id: string;
	from: string;
	to: string;
	label: string | null;
	op: string;
	category?: 'interaction' | 'structure';
	data: { dir: 'push' | 'pull'; payload: string[] }[];
}

export interface DimFlow {
	id: string;
	name: string;
	description: string | null;
	steps: { edge: string; label: string | null }[];
}

export interface DimModel {
	version: string;
	nodes: DimNode[];
	edges: DimEdge[];
	flows?: DimFlow[];
}

export interface Tree {
	nodes: Map<string, DimNode>;
	children: Map<string | null, string[]>;
	edges: DimEdge[];
	flows: DimFlow[];
}

export function buildTree(model: DimModel): Tree {
	const nodes = new Map<string, DimNode>();
	const children = new Map<string | null, string[]>();
	for (const n of model.nodes) {
		nodes.set(n.id, n);
		const list = children.get(n.parent) ?? [];
		list.push(n.id);
		children.set(n.parent, list);
	}
	return { nodes, children, edges: model.edges, flows: model.flows ?? [] };
}

function hasChildren(tree: Tree, id: string): boolean {
	return (tree.children.get(id)?.length ?? 0) > 0;
}

/** Level zoom Z1–Z4. Z1 hanya top-level; tiap level membuka satu jenis elemen lagi. */
export const LEVELS = [
	{ level: 1, label: 'Sistem', opens: [] as string[] },
	{ level: 2, label: 'Container', opens: ['system'] },
	{ level: 3, label: 'Komponen', opens: ['system', 'container'] },
	{ level: 4, label: 'Kode', opens: ['system', 'container', 'component', 'code'] },
] as const;

export function expandedForLevel(tree: Tree, level: number): Set<string> {
	const opens = LEVELS.find((l) => l.level === level)?.opens ?? [];
	const out = new Set<string>();
	for (const n of tree.nodes.values()) {
		if ((opens as readonly string[]).includes(n.kind) && hasChildren(tree, n.id)) out.add(n.id);
	}
	return out;
}

export function sameSet(a: Set<string>, b: Set<string>): boolean {
	return a.size === b.size && [...a].every((x) => b.has(x));
}

function ancestry(tree: Tree, id: string): string[] {
	const chain: string[] = [];
	let cur: string | null = id;
	while (cur !== null) {
		chain.unshift(cur);
		cur = tree.nodes.get(cur)?.parent ?? null;
	}
	return chain;
}

/** vis(x): leluhur-atau-diri-sendiri x yang berada di frontier (§10.2). */
export function visible(tree: Tree, expanded: Set<string>, id: string): string {
	for (const step of ancestry(tree, id)) {
		if (!expanded.has(step) || !hasChildren(tree, step)) return step;
	}
	return id;
}

export interface LiftedEdge {
	from: string;
	to: string;
	sources: string[];
	ops: string[];
	/** True kalau semua relasi asal struktural (extends, implements, owns, refers). */
	structural: boolean;
	labels: string[];
	data: { dir: 'push' | 'pull'; payload: string[] }[];
}

/** Lifting + aggregasi per pasangan berarah (§10.2, §10.3). */
export function liftEdges(tree: Tree, expanded: Set<string>): LiftedEdge[] {
	const groups = new Map<string, LiftedEdge>();
	for (const e of tree.edges) {
		const from = visible(tree, expanded, e.from);
		const to = visible(tree, expanded, e.to);
		// Rekursi digambar sebagai loop hanya kalau elemennya sendiri terlihat (§10.2).
		const recursion = e.from === e.to && from === e.from;
		if (from === to && !recursion) continue;
		const key = `${from}\u0000${to}`;
		let g = groups.get(key);
		if (!g) {
			g = { from, to, sources: [], ops: [], structural: true, labels: [], data: [] };
			groups.set(key, g);
		}
		g.sources.push(e.id);
		if (e.category !== 'structure') g.structural = false;
		if (!g.ops.includes(e.op)) g.ops.push(e.op);
		if (e.label) g.labels.push(e.label);
		for (const d of e.data) {
			let entry = g.data.find((x) => x.dir === d.dir);
			if (!entry) {
				entry = { dir: d.dir, payload: [] };
				g.data.push(entry);
			}
			for (const p of d.payload) if (!entry.payload.includes(p)) entry.payload.push(p);
		}
	}
	return [...groups.values()];
}

/** Satu langkah flow setelah di-lift ke level yang sedang tampil. */
export interface FlowStep {
	/** Indeks panah di hasil `liftEdges`. */
	route: number;
	/** Nomor step asli (1-based) yang tergabung di langkah ini. */
	steps: number[];
	labels: string[];
}

/**
 * Lifting flow (§12): step yang relasinya menjadi internal disembunyikan, dan step
 * berurutan yang jatuh ke panah yang sama digabung jadi satu langkah.
 */
export function liftFlow(tree: Tree, flow: DimFlow, lifted: LiftedEdge[]): FlowStep[] {
	const out: FlowStep[] = [];
	flow.steps.forEach((step, i) => {
		const route = lifted.findIndex((l) => l.sources.includes(step.edge));
		if (route < 0) return;
		const label = step.label ?? tree.edges.find((e) => e.id === step.edge)?.label ?? null;
		const last = out[out.length - 1];
		if (last && last.route === route) {
			last.steps.push(i + 1);
			if (label) last.labels.push(label);
			return;
		}
		out.push({ route, steps: [i + 1], labels: label ? [label] : [] });
	});
	return out;
}

// ---------------------------------------------------------------------------
// Layout: elemen tertutup = "tempat" (kotak solid), elemen terbuka = "wilayah"
// (batas putus-putus) yang membungkus anaknya. Arah susunan berganti per kedalaman.
// ---------------------------------------------------------------------------

export const PLACE_W = 168;
export const PLACE_H = 64;
const GAP = 22;
const TOP_GAP = 40;
const PAD = 14;
const HEADER = 42;

export interface Box {
	id: string;
	x: number;
	y: number;
	w: number;
	h: number;
	region: boolean;
	depth: number;
	/** Tipe kode (class, interface, ...) yang terbuka, digambar sebagai kartu class diagram. */
	card?: boolean;
	/** Baris field/method di dalam kartu, dengan id kartunya. */
	member?: string;
	/** Baris method pertama setelah field: diberi garis pemisah. */
	divider?: boolean;
}

export interface Layout {
	width: number;
	height: number;
	boxes: Box[];
}

type Dir = 'row' | 'column';

// Kartu tipe: kepala (nama, jenis, parameter konstruktor), lalu baris field dan method.
const TYPE_FORMS = new Set(['class', 'interface', 'struct', 'enum', 'trait']);
const CARD_W = 300;
const CARD_HEAD = 60;
const ROW = 26;
const CARD_FOOT = 6;

/** Field lebih dulu, lalu method, seperti class diagram. */
function members(tree: Tree, id: string): { fields: string[]; methods: string[] } {
	const kids = tree.children.get(id) ?? [];
	const isField = (k: string) => tree.nodes.get(k)?.code?.form === 'field';
	return { fields: kids.filter(isField), methods: kids.filter((k) => !isField(k)) };
}

export function isCard(tree: Tree, expanded: Set<string>, id: string): boolean {
	const n = tree.nodes.get(id);
	const kids = tree.children.get(id) ?? [];
	return (
		n?.kind === 'code' &&
		TYPE_FORMS.has(n.code?.form ?? '') &&
		expanded.has(id) &&
		kids.length > 0 &&
		kids.every((k) => !hasChildren(tree, k))
	);
}

function measure(tree: Tree, expanded: Set<string>, id: string, dir: Dir): { w: number; h: number } {
	if (isCard(tree, expanded, id)) {
		return { w: CARD_W, h: CARD_HEAD + (tree.children.get(id)?.length ?? 0) * ROW + CARD_FOOT };
	}
	if (!expanded.has(id) || !hasChildren(tree, id)) return { w: PLACE_W, h: PLACE_H };
	const inner = (tree.children.get(id) ?? []).map((c) => measure(tree, expanded, c, flip(dir)));
	const content = stack(inner, dir, GAP);
	return { w: content.w + PAD * 2, h: content.h + PAD * 2 + HEADER };
}

function flip(dir: Dir): Dir {
	return dir === 'row' ? 'column' : 'row';
}

function stack(sizes: { w: number; h: number }[], dir: Dir, gap: number) {
	const gaps = gap * Math.max(0, sizes.length - 1);
	return dir === 'row'
		? { w: sizes.reduce((s, x) => s + x.w, 0) + gaps, h: Math.max(0, ...sizes.map((x) => x.h)) }
		: { w: Math.max(0, ...sizes.map((x) => x.w)), h: sizes.reduce((s, x) => s + x.h, 0) + gaps };
}

function place(tree: Tree, expanded: Set<string>, id: string, x: number, y: number, dir: Dir, depth: number, out: Box[]) {
	const size = measure(tree, expanded, id, dir);
	if (isCard(tree, expanded, id)) {
		out.push({ id, x, y, w: size.w, h: size.h, region: false, card: true, depth });
		const { fields, methods } = members(tree, id);
		let ry = y + CARD_HEAD;
		for (const m of [...fields, ...methods]) {
			const divider = fields.length > 0 && m === methods[0];
			out.push({ id: m, x, y: ry, w: size.w, h: ROW, region: false, member: id, divider, depth: depth + 1 });
			ry += ROW;
		}
		return;
	}
	const region = expanded.has(id) && hasChildren(tree, id);
	out.push({ id, x, y, w: size.w, h: size.h, region, depth });
	if (!region) return;
	const childDir = flip(dir);
	let cx = x + PAD;
	let cy = y + PAD + HEADER;
	for (const c of tree.children.get(id) ?? []) {
		const s = measure(tree, expanded, c, childDir);
		place(tree, expanded, c, cx, cy, childDir, depth + 1, out);
		if (dir === 'row') cx += s.w + GAP;
		else cy += s.h + GAP;
	}
}

export function layout(tree: Tree, expanded: Set<string>): Layout {
	const boxes: Box[] = [];
	let x = 0;
	let height = 0;
	// Seperti konvensi C4: orang di kiri, sistem sendiri di tengah, sistem eksternal di kanan.
	// Urutan deklarasi tidak bisa diandalkan karena file yang di-import selalu dibaca lebih dulu.
	const rank = (id: string) => {
		const n = tree.nodes.get(id)!;
		return n.kind === 'person' ? 0 : n.external ? 2 : 1;
	};
	const top = [...(tree.children.get(null) ?? [])].sort((a, b) => rank(a) - rank(b));
	for (const id of top) {
		// Top-level berjajar; isi wilayah top-level disusun ke bawah.
		const s = measure(tree, expanded, id, 'column');
		place(tree, expanded, id, x, 0, 'column', 0, boxes);
		x += s.w + TOP_GAP;
		height = Math.max(height, s.h);
	}
	return { width: Math.max(PLACE_W, x - TOP_GAP), height, boxes };
}

/** Titik di tepi kotak pada garis dari pusat kotak menuju (tx, ty). */
export function borderPoint(b: Box, tx: number, ty: number): { x: number; y: number } {
	const cx = b.x + b.w / 2;
	const cy = b.y + b.h / 2;
	const dx = tx - cx;
	const dy = ty - cy;
	if (dx === 0 && dy === 0) return { x: cx, y: cy };
	const sx = dx === 0 ? Infinity : b.w / 2 / Math.abs(dx);
	const sy = dy === 0 ? Infinity : b.h / 2 / Math.abs(dy);
	const s = Math.min(sx, sy);
	return { x: cx + dx * s, y: cy + dy * s };
}
