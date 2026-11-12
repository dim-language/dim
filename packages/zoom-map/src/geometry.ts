// Bentuk garis panah di peta: lurus, melengkung menghindari kotak, loop rekursi,
// atau masuk dari samping ke baris kartu class diagram.

import type { Box } from './layout';

export interface Geometry {
	svg: (cls: string, attrs: string) => string;
	mid: { x: number; y: number };
}

const center = (b: Box) => ({ x: b.x + b.w / 2, y: b.y + b.h / 2 });

/** Apakah ruas p→q memotong kotak (Liang-Barsky, kotak sedikit diciutkan). */
function crosses(p: { x: number; y: number }, q: { x: number; y: number }, box: Box): boolean {
	const m = 2;
	const dx = q.x - p.x;
	const dy = q.y - p.y;
	let t0 = 0;
	let t1 = 1;
	const edges: [number, number][] = [
		[-dx, p.x - (box.x + m)],
		[dx, box.x + box.w - m - p.x],
		[-dy, p.y - (box.y + m)],
		[dy, box.y + box.h - m - p.y],
	];
	for (const [pp, qq] of edges) {
		if (pp === 0) {
			if (qq < 0) return false;
			continue;
		}
		const r = qq / pp;
		if (pp < 0) t0 = Math.max(t0, r);
		else t1 = Math.min(t1, r);
		if (t0 > t1) return false;
	}
	return true;
}

/**
 * Bentuk garis untuk satu panah: garis lurus, lengkung yang menghindari kotak lain,
 * loop rekursi, atau lengkung antar baris di kartu yang sama.
 */
export function geometry(a: Box, b: Box, obstacles: Box[]): Geometry {
	const curve = (d: string, mid: { x: number; y: number }): Geometry => ({
		svg: (cls, attrs) => `<path class="${cls}" ${attrs} fill="none" d="${d}"/>`,
		mid,
	});
	if (a.id === b.id) {
		// Rekursi. Baris kartu: loop di sisi kanan; kotak biasa: dari atas kembali ke kanan.
		if (a.member) {
			const x = a.x + a.w;
			return curve(`M${x},${a.y + 5} C${x + 30},${a.y - 8} ${x + 30},${a.y + a.h + 8} ${x},${a.y + a.h - 5}`, { x: x + 23, y: a.y + a.h / 2 });
		}
		const x1 = a.x + a.w - 34;
		const x2 = a.x + a.w;
		const y2 = a.y + 18;
		return curve(`M${x1},${a.y} C${x1},${a.y - 26} ${x2 + 26},${y2} ${x2},${y2}`, { x: x2 + 4, y: a.y - 6 });
	}
	if (a.member && a.member === b.member) {
		// Dua baris di kartu yang sama: garis lurus akan tertutup baris di antaranya.
		const x = a.x + a.w;
		const y1 = a.y + a.h / 2;
		const y2 = b.y + b.h / 2;
		const bulge = 26 + Math.min(30, Math.abs(y2 - y1) / 4);
		return curve(`M${x},${y1} C${x + bulge},${y1} ${x + bulge},${y2} ${x},${y2}`, { x: x + bulge * 0.75, y: (y1 + y2) / 2 });
	}
	if (a.member || b.member) {
		// Baris kartu dimasuki dari samping supaya garis tidak lewat di bawah baris lain.
		const end = (box: Box, other: Box) => {
			if (!box.member) return { ...borderPoint(box, other.x + other.w / 2, other.y + other.h / 2), dx: 0 };
			const left = other.x + other.w / 2 < box.x + box.w / 2;
			return { x: left ? box.x : box.x + box.w, y: box.y + box.h / 2, dx: left ? -1 : 1 };
		};
		const p = end(a, b);
		const q = end(b, a);
		const reach = 40;
		const c1 = p.dx ? { x: p.x + p.dx * reach, y: p.y } : { x: p.x + (q.x - p.x) * 0.3, y: p.y + (q.y - p.y) * 0.3 };
		const c2 = q.dx ? { x: q.x + q.dx * reach, y: q.y } : { x: q.x + (p.x - q.x) * 0.3, y: q.y + (p.y - q.y) * 0.3 };
		const f = (n: number) => n.toFixed(1);
		// Titik tengah kurva Bezier kubik (t = 0.5).
		const mid = { x: (p.x + 3 * c1.x + 3 * c2.x + q.x) / 8, y: (p.y + 3 * c1.y + 3 * c2.y + q.y) / 8 };
		return curve(`M${f(p.x)},${f(p.y)} C${f(c1.x)},${f(c1.y)} ${f(c2.x)},${f(c2.y)} ${f(q.x)},${f(q.y)}`, mid);
	}
	const ca = center(a);
	const cb = center(b);
	const hits = obstacles.filter((o) => o.id !== a.id && o.id !== b.id && crosses(ca, cb, o));
	if (hits.length) {
		// Melengkung ke bawah (atau ke kanan untuk garis tegak) sejauh yang perlu untuk melewati kotak.
		const len = Math.hypot(cb.x - ca.x, cb.y - ca.y);
		let nx = -(cb.y - ca.y) / len;
		let ny = (cb.x - ca.x) / len;
		if (ny < 0 || (ny === 0 && nx < 0)) {
			nx = -nx;
			ny = -ny;
		}
		const clearance = Math.max(
			...hits.map((o) => {
				const c = center(o);
				const side = (c.x - ca.x) * nx + (c.y - ca.y) * ny;
				return side + Math.abs(nx) * (o.w / 2) + Math.abs(ny) * (o.h / 2) + 14;
			}),
		);
		const c = { x: (ca.x + cb.x) / 2 + nx * clearance * 2, y: (ca.y + cb.y) / 2 + ny * clearance * 2 };
		const p1 = borderPoint(a, c.x, c.y);
		const p2 = borderPoint(b, c.x, c.y);
		const f = (n: number) => n.toFixed(1);
		return curve(`M${f(p1.x)},${f(p1.y)} Q${f(c.x)},${f(c.y)} ${f(p2.x)},${f(p2.y)}`, {
			x: (p1.x + 2 * c.x + p2.x) / 4,
			y: (p1.y + 2 * c.y + p2.y) / 4,
		});
	}
	const p1 = borderPoint(a, cb.x, cb.y);
	const p2 = borderPoint(b, ca.x, ca.y);
	return {
		svg: (cls, attrs) =>
			`<line class="${cls}" ${attrs} x1="${p1.x.toFixed(1)}" y1="${p1.y.toFixed(1)}" x2="${p2.x.toFixed(1)}" y2="${p2.y.toFixed(1)}"/>`,
		mid: { x: (p1.x + p2.x) / 2, y: (p1.y + p2.y) / 2 },
	};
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
