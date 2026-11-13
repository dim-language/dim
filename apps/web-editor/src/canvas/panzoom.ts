// Geser dan perbesar kanvas. Panggung peta berukuran piksel tetap; yang berubah hanya
// `transform: translate() scale()` di pembungkusnya. Tanpa animasi.

export interface Rect {
	left: number;
	top: number;
	width: number;
	height: number;
}

export interface PanZoomOptions {
	/** Elemen kanvas yang menerima drag, scroll, pinch, dan tombol keyboard. */
	viewport: HTMLElement;
	/** Pembungkus panggung yang diberi transform. */
	world: HTMLElement;
	/** Ukuran isi dalam piksel layout (lebar/tinggi panggung), atau null kalau belum ada peta. */
	content(): { width: number; height: number } | null;
	/** Bagian kanvas yang tidak tertutup panel mengambang, dalam koordinat kanvas. */
	freeArea(): Rect;
	/** Dipanggil setiap skala berubah (1 = ukuran asli). */
	onZoom?(scale: number): void;
}

export interface PanZoom {
	fit(): void;
	/** Pas ke layar hanya kalau sebagian peta berada di luar ruang bebas kanvas. */
	fitIfOverflowing(): void;
	zoomBy(factor: number): void;
	panBy(dx: number, dy: number): void;
}

const MIN = 0.15;
const MAX = 3;
const FIT_MAX = 1.25;
const PAD = 24;
const DRAG_THRESHOLD = 4;

const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

export function createPanZoom(options: PanZoomOptions): PanZoom {
	const { viewport, world } = options;
	let x = 0;
	let y = 0;
	let k = 1;

	let reported = 0;
	const apply = () => {
		world.style.transform = `translate(${x}px, ${y}px) scale(${k})`;
		if (k !== reported) {
			reported = k;
			options.onZoom?.(k);
		}
	};

	const zoomAt = (factor: number, cx: number, cy: number) => {
		const next = clamp(k * factor, MIN, MAX);
		x = cx - ((cx - x) * next) / k;
		y = cy - ((cy - y) * next) / k;
		k = next;
		apply();
	};

	const center = () => {
		const a = options.freeArea();
		return { cx: a.left + a.width / 2, cy: a.top + a.height / 2 };
	};

	const fit = () => {
		const size = options.content();
		if (!size || size.width === 0 || size.height === 0) return;
		const a = options.freeArea();
		const w = Math.max(a.width - PAD * 2, 50);
		const h = Math.max(a.height - PAD * 2, 50);
		k = clamp(Math.min(w / size.width, h / size.height), MIN, FIT_MAX);
		// Dibulatkan ke piksel utuh: pada skala 100% kotak peta jatuh tepat di grid 8px, tanpa tepi yang buram.
		x = Math.round(a.left + (a.width - size.width * k) / 2);
		y = Math.round(a.top + Math.max(PAD, (a.height - size.height * k) / 2));
		apply();
	};

	/** Isi peta keluar dari ruang bebas kanvas (misalnya setelah sebuah elemen dibuka dan peta melebar). */
	const overflows = () => {
		const size = options.content();
		if (!size) return false;
		const a = options.freeArea();
		return x < a.left || y < a.top || x + size.width * k > a.left + a.width || y + size.height * k > a.top + a.height;
	};

	const panBy = (dx: number, dy: number) => {
		x += dx;
		y += dy;
		apply();
	};

	const local = (ev: { clientX: number; clientY: number }) => {
		const r = viewport.getBoundingClientRect();
		return { px: ev.clientX - r.left, py: ev.clientY - r.top };
	};

	// Scroll menggeser; Ctrl/Cmd+scroll dan pinch trackpad (yang dikirim sebagai ctrl+wheel) memperbesar.
	viewport.addEventListener(
		'wheel',
		(ev) => {
			ev.preventDefault();
			const unit = ev.deltaMode === 1 ? 16 : ev.deltaMode === 2 ? viewport.clientHeight : 1;
			if (ev.ctrlKey || ev.metaKey) {
				const { px, py } = local(ev);
				// Satu takik roda mouse (~100) dibatasi supaya tidak melompat; delta pinch yang kecil tetap halus.
				zoomAt(Math.exp(-clamp(ev.deltaY * unit, -30, 30) * 0.01), px, py);
			} else {
				panBy(-ev.deltaX * unit, -ev.deltaY * unit);
			}
		},
		{ passive: false },
	);

	// Drag dengan satu jari/mouse, pinch dengan dua jari.
	const pointers = new Map<number, { px: number; py: number }>();
	let drag: { id: number; px: number; py: number; moved: boolean } | null = null;
	let pinch: { dist: number } | null = null;
	let suppressClick = false;

	const distance = () => {
		const [a, b] = [...pointers.values()];
		return Math.hypot(a.px - b.px, a.py - b.py);
	};

	viewport.addEventListener('pointerdown', (ev) => {
		if (ev.pointerType === 'mouse' && ev.button !== 0) return;
		pointers.set(ev.pointerId, local(ev));
		if (pointers.size === 1) {
			drag = { id: ev.pointerId, ...local(ev), moved: false };
		} else if (pointers.size === 2) {
			drag = null;
			pinch = { dist: distance() };
		}
	});

	viewport.addEventListener('pointermove', (ev) => {
		if (!pointers.has(ev.pointerId)) return;
		const p = local(ev);
		pointers.set(ev.pointerId, p);
		if (pinch && pointers.size === 2) {
			const d = distance();
			const [a, b] = [...pointers.values()];
			if (pinch.dist > 0) zoomAt(d / pinch.dist, (a.px + b.px) / 2, (a.py + b.py) / 2);
			pinch.dist = d;
			suppressClick = true;
			return;
		}
		if (!drag || drag.id !== ev.pointerId) return;
		const dx = p.px - drag.px;
		const dy = p.py - drag.py;
		if (!drag.moved && Math.hypot(dx, dy) < DRAG_THRESHOLD) return;
		if (!drag.moved) {
			drag.moved = true;
			viewport.setPointerCapture(ev.pointerId);
			viewport.classList.add('is-dragging');
		}
		panBy(dx, dy);
		drag.px = p.px;
		drag.py = p.py;
	});

	const release = (ev: PointerEvent) => {
		pointers.delete(ev.pointerId);
		if (drag?.id === ev.pointerId) {
			// Drag yang sungguh menggeser tidak dihitung sebagai klik pada kotak di bawahnya.
			if (drag.moved) suppressClick = true;
			drag = null;
			viewport.classList.remove('is-dragging');
		}
		if (pointers.size < 2) pinch = null;
	};
	viewport.addEventListener('pointerup', release);
	viewport.addEventListener('pointercancel', release);

	viewport.addEventListener(
		'click',
		(ev) => {
			if (!suppressClick) return;
			suppressClick = false;
			ev.stopPropagation();
			ev.preventDefault();
		},
		true,
	);

	// Browser menggulung kanvas saat fokus keyboard pindah ke kotak di luar layar. Gulungan itu
	// diubah jadi geser, supaya kotak yang difokus tetap terlihat tanpa merusak transform.
	viewport.addEventListener('scroll', () => {
		const dx = viewport.scrollLeft;
		const dy = viewport.scrollTop;
		if (dx === 0 && dy === 0) return;
		viewport.scrollLeft = 0;
		viewport.scrollTop = 0;
		panBy(-dx, -dy);
	});

	// Keyboard: panah menggeser, + dan − memperbesar/memperkecil, 0 pas ke layar.
	viewport.addEventListener('keydown', (ev) => {
		if (ev.ctrlKey || ev.metaKey || ev.altKey) return;
		const step = ev.shiftKey ? 160 : 48;
		const { cx, cy } = center();
		switch (ev.key) {
			case 'ArrowLeft':
				panBy(step, 0);
				break;
			case 'ArrowRight':
				panBy(-step, 0);
				break;
			case 'ArrowUp':
				panBy(0, step);
				break;
			case 'ArrowDown':
				panBy(0, -step);
				break;
			case '+':
			case '=':
				zoomAt(1.2, cx, cy);
				break;
			case '-':
			case '_':
				zoomAt(1 / 1.2, cx, cy);
				break;
			case '0':
				fit();
				break;
			default:
				return;
		}
		ev.preventDefault();
	});

	apply();
	return {
		fit,
		fitIfOverflowing() {
			if (overflows()) fit();
		},
		zoomBy(factor) {
			const { cx, cy } = center();
			zoomAt(factor, cx, cy);
		},
		panBy,
	};
}
