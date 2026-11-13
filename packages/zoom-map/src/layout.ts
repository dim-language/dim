// Layout peta: elemen tertutup = "tempat" (kotak solid), elemen terbuka = "wilayah"
// (batas putus-putus) yang membungkus anaknya. Arah susunan berganti per kedalaman.
// Tipe kode yang terbuka (class, interface, ...) menjadi kartu dengan baris field dan method.

import { hasChildren, type Tree } from './model';


// Semua ukuran kelipatan 8, supaya setiap kotak jatuh di grid 8px. Harus sama dengan crates/dim-map/src/layout.rs.
const PLACE_W = 168;
const PLACE_H = 64;
const GAP = 24;
const TOP_GAP = 40;
const PAD = 16;
const HEADER = 48;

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
const CARD_W = 304;
const CARD_HEAD = 64;
const ROW = 24;
const CARD_FOOT = 8;

/** Field lebih dulu, lalu method, seperti class diagram. */
function members(tree: Tree, id: string): { fields: string[]; methods: string[] } {
	const kids = tree.children.get(id) ?? [];
	const isField = (k: string) => tree.nodes.get(k)?.code?.form === 'field';
	return { fields: kids.filter(isField), methods: kids.filter((k) => !isField(k)) };
}

function isCard(tree: Tree, expanded: Set<string>, id: string): boolean {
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
