// Model peta zoom: membaca output JSON parser dim, lalu menghitung lifting, aggregasi
// (spesifikasi §10), dan lifting flow (§12). Dipakai saat build (render awal) dan di browser.

/** Lokasi di sumber (§9). Baris dan kolom mulai dari 1; kolom dihitung per karakter. */
export interface DimSpan {
	file: string;
	line: number;
	col: number;
	endLine: number;
	endCol: number;
}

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
	span?: DimSpan;
}

export interface DimEdge {
	id: string;
	from: string;
	to: string;
	label: string | null;
	op: string;
	category?: 'interaction' | 'structure';
	data: { dir: 'push' | 'pull'; payload: string[] }[];
	span?: DimSpan;
}

export interface DimFlow {
	id: string;
	name: string;
	description: string | null;
	steps: { edge: string; label: string | null }[];
	span?: DimSpan;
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

export function hasChildren(tree: Tree, id: string): boolean {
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
