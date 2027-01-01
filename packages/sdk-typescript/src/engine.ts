// `@dim/sdk`: wrapper untuk core SDK (`crates/dim-sdk`) lewat WASM (`crates/dim-web`). Tidak ada aturan atau teks
// di sini; setiap fungsi hanya memindahkan JSON. Tanpa DOM, jadi bisa dipakai di browser, Node, dan Bun.

import init, { WebMap, compileProject as compile, formatFile as format, modelSchema as schema, projectDeployment as deploy } from '../wasm/dim_web.js';
import type { DimBackground, DimIcon, DimModel, DimSpan, DimOp, DimType } from './model.js';

/** Satu error (§15). DIM 0.6 tidak punya peringatan; setiap pelanggaran adalah error. */
export interface Diagnostic extends DimSpan {
	severity: 'error';
	code: string;
	/** Pesan dalam bahasa Inggris. */
	message: string;
	/** Pesan yang sama dalam bahasa Indonesia. */
	messageId: string;
}

export interface CompiledProject {
	/** `null` kalau ada minimal satu error. `spans` selalu diisi. */
	model: DimModel | null;
	diagnostics: Diagnostic[];
	files: string[];
}

export interface FormattedFile {
	text: string | null;
	diagnostics: Diagnostic[];
}

/** Bahasa teks peta. */
export type MapLanguage = 'id' | 'en';

/** Kotak di layout penuh (`dim::map::MapBox`). */
export interface Box {
	id: string;
	x: number;
	y: number;
	w: number;
	h: number;
	region: boolean;
	depth: number;
	card: boolean;
	/** Untuk baris kartu: id kartunya. */
	member: string | null;
	/** Untuk baris field atau varian (bukan elemen): namanya. Id baris itu `<kartu>#<nama>`. */
	field: string | null;
	divider: boolean;
}

/** Pilihan pengguna di peta (`dim::map::MapView`). Simpan apa adanya dan kirim balik ke `DimMap`. */
export interface MapView {
	expanded: string[];
	flow: string | null;
	pinned: number | null;
}

/** `dim::map::view::ViewBox`. */
export interface ViewBox {
	rect: Box;
	kind: { type: 'place'; opens: boolean } | { type: 'region' | 'card' | 'member' };
	text: string;
	kindLabel: string;
	/** Ikon dari `style` di `dim.config` (§5.6), kalau ada. */
	icon?: DimIcon;
	/** Token latar dari `style`; `neutral` kalau tidak ada yang cocok. */
	background: DimBackground;
	/** Elemen eksternal, selalu digambar dengan garis putus-putus. */
	external: boolean;
	description: string | null;
	detail: string | null;
	visibility: string | null;
	visibilityName: string | null;
	memberTitle: string | null;
	isStatic: boolean;
	isAbstract: boolean;
	label: string;
}

export interface ViewEdge {
	path: string | null;
	structural: boolean;
	inFlow: boolean;
	hot: boolean;
}

export interface ViewRoute {
	from: string;
	to: string;
	meta: string;
}

export interface ViewFlow {
	id: string;
	name: string;
	steps: string;
	selected: boolean;
}

/** Satu baris daftar langkah: langkah, atau judul cabang (`route` null) sebelum isi cabangnya. */
export interface ViewStep {
	/** Nomor di level ini (§12.3), mis. `"4a.1"`; untuk judul cabang `"4a"`. */
	number: string;
	/** Kedalaman cabang, 0 untuk jalur utama. */
	depth: number;
	route: number | null;
	from: string;
	to: string;
	meta: string;
}

export interface ViewFlowDetail {
	title: string;
	description: string | null;
	steps: ViewStep[];
	hidden: string | null;
}

export interface Badge {
	route: number;
	at: { x: number; y: number };
	width: number;
	text: string;
}

/** Semua yang digambar untuk satu `MapView` (`dim::map::MapViewModel`). */
export interface MapViewModel {
	width: number;
	height: number;
	boxes: ViewBox[];
	edges: ViewEdge[];
	badges: Badge[];
	routes: ViewRoute[];
	empty: string | null;
	flows: ViewFlow[];
	flow: ViewFlowDetail | null;
	to: string;
}

/** Satu model yang sudah di-layout. Panggil `free()` kalau tidak dipakai lagi. */
export interface DimMap {
	view(state: MapView, language: MapLanguage): MapViewModel;
	/** Buka/tutup elemen sesuai zoom. `changed` false kalau isinya tetap. */
	atZoom(state: MapView, scale: number): { changed: boolean; state: MapView };
	selectFlow(state: MapView, id: string): MapView;
	pin(state: MapView, route: number): MapView;
	/** Bawa keadaan dari model lain ke model ini. */
	carry(state: MapView): MapView;
	/** Elemen yang menampilkan `id`: dirinya, atau leluhurnya yang tertutup. */
	visible(state: MapView, id: string): string;
	box(id: string): Box | undefined;
	openingScale(id: string): number;
	free(): void;
}

let initialization: Promise<void> | undefined;
let ready = false;

/** Muat modul WebAssembly yang sama di browser (URL) atau Node/Bun (isi file). */
export function initDim(): Promise<void> {
	initialization ??= load().then(() => {
		ready = true;
	}).catch((error) => {
		initialization = undefined;
		throw error;
	});
	return initialization;
}

async function load() {
	if (typeof process !== 'undefined' && process.versions?.node) {
		const fsModule = 'node:fs/promises';
		const fs: typeof import('node:fs/promises') = await import(/* @vite-ignore */ fsModule);
		await init({ module_or_path: await fs.readFile(wasmFileUrl()) });
	} else {
		await init();
	}
}

// Vite's module runner (astro dev) on Bun can't run `import.meta.resolve`: Bun's `module.register` is a stub,
// so Vite's resolve hook never takes effect. In that case `import.meta.url` still points at this source file.
function wasmFileUrl(): URL {
	try {
		return new URL(import.meta.resolve('@dim/sdk/wasm'));
	} catch {
		return new URL('../wasm/dim_web_bg.wasm', import.meta.url);
	}
}

function requireDim() {
	if (!ready) throw new Error('Call and await initDim() before using DIM.');
}

export function compileProject(entry: string, files: Readonly<Record<string, string>>): CompiledProject {
	requireDim();
	return JSON.parse(compile(entry, JSON.stringify(files)));
}

/** JSON Schema model (§16), sebagai objek. */
export function modelSchema(): object {
	requireDim();
	return JSON.parse(schema());
}

export function formatFile(name: string, text: string): FormattedFile {
	requireDim();
	return JSON.parse(format(name, text));
}

/** Keadaan awal: belum ada yang terbuka, `flow` disorot kalau diberikan. */
export function emptyView(flow: string | null = null): MapView {
	return { expanded: [], flow, pinned: null };
}

export function createMap(model: DimModel): DimMap {
	requireDim();
	const map = new WebMap(JSON.stringify(model));
	const s = (state: MapView) => JSON.stringify(state);
	return {
		view: (state, language) => JSON.parse(map.view(s(state), language)),
		atZoom: (state, scale) => JSON.parse(map.atZoom(s(state), scale)),
		selectFlow: (state, id) => JSON.parse(map.selectFlow(s(state), id)),
		pin: (state, route) => JSON.parse(map.pin(s(state), route)),
		carry: (state) => JSON.parse(map.carry(s(state))),
		visible: (state, id) => map.visible(s(state), id),
		box: (id) => JSON.parse(map.boxOf(id)) ?? undefined,
		openingScale: (id) => map.openingScale(id),
		free: () => map.free(),
	};
}

/** Node, placement, infrastructure or outside software element in one environment. */
export interface DeploymentBox extends Omit<ViewBox, 'label'> {
	container: string | null;
	replicas: number | null;
	omitted: boolean;
}

export interface DeploymentRoute {
	edge: {
		from: string;
		to: string;
		/** Original software IDs and infra IDs prefixed with "infra:". */
		sources: string[];
		ops: DimOp[];
		structural: boolean;
		label?: string;
		data: { dir: 'push' | 'pull'; types: DimType[] }[];
	};
	path: string;
	meta: string;
}

export interface DeploymentProjection {
	width: number;
	height: number;
	maxDepth: number;
	boxes: DeploymentBox[];
	routes: DeploymentRoute[];
}

/** Project a named environment. Omit expanded for full detail, or pass [] for closed nodes. */
export function projectDeployment(
	model: DimModel,
	environment: string,
	expanded: readonly string[] | null = null,
	language: MapLanguage = 'en',
): DeploymentProjection {
	requireDim();
	return JSON.parse(deploy(JSON.stringify(model), environment, JSON.stringify(expanded), language));
}
