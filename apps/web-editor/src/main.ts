// Editor web dim: teks adalah sumber kebenaran, peta zoom adalah tampilannya.
// File ini hanya merangkai modul: editor, compiler, peta, kanvas, dan panel.

import '@dim/zoom-map/map.css';
import './styles/tokens.css';
import './styles/app.css';

import { createZoomMap, type DimModel } from '@dim/zoom-map';
import exampleMain from '../../../examples/shop/main.dim?raw';
import examplePayment from '../../../examples/shop/payment.dim?raw';
import exampleShop from '../../../examples/shop/shop.dim?raw';
import exampleToBe from '../../../examples/shop/to-be.dim?raw';
import { createPanZoom, type Rect } from './canvas/panzoom';
import { compile, loadCompiler, type CompileResult } from './compiler';
import { createEditor } from './editor/setup';
import { createCanvasState } from './panels/canvas-state';
import { setupCodePanel } from './panels/code-panel';
import { renderDetail } from './panels/detail';
import { setupFiles } from './panels/files';
import { setupMenu } from './panels/menu';
import { problemSummary, renderProblems } from './panels/problems';
import { setupSidePanel } from './panels/side-panel';
import { setupTabs } from './panels/tabs';
import { setupTopbar } from './panels/topbar';
import { nodeAt, offsetToLineCol } from './positions';
import { fileMap, fileOf, freshName, loadProject, saveProject, type Project } from './project';
import { createStorage } from './storage';

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;

const AUTO_DELAY = 250;
/** Jarak panel ke tepi jendela dan ke isi kanvas; sama dengan --gutter di tokens.css. */
const GAP = 12;
/** Lebar terkecil kapsul level Z1–Z4 sebelum nama levelnya terpotong. */
const MIN_LEVELS_WIDTH = 320;

const storage = createStorage();
const app = $('app');
const workspace = $('workspace');
const canvasArea = $('canvas-area');
const canvas = $('canvas');
const stage = $('stage');
const codePanel = $('code-panel');
const sidePanel = $('side-panel');
const problems = $('problems');
const viewControls = document.querySelector<HTMLElement>('.view-controls')!;
const mapTop = document.querySelector<HTMLElement>('.map-top')!;

// ------------------------------------------------------------------ Keadaan

/** Contoh toko online: `main.dim` meng-import dua file, `to-be.dim` meng-amends `main.dim`. */
const EXAMPLE: Project = {
	files: [
		{ name: 'main.dim', text: exampleMain },
		{ name: 'shop.dim', text: exampleShop },
		{ name: 'payment.dim', text: examplePayment },
		{ name: 'to-be.dim', text: exampleToBe },
	],
	active: 'main.dim',
	entry: 'main.dim',
};

let project = loadProject(storage, EXAMPLE);
/** Naik setiap project berubah (isi, nama, daftar file, atau file utama). */
let version = 0;
/** Hasil kompilasi terakhir dan versi project yang dikompilasi. */
let result: CompileResult | null = null;
let compiledVersion = -1;
/** Model valid terakhir; peta menahannya selama teks error. */
let shown: DimModel | null = null;
let compilerReady = false;
let fitted = false;
let pendingFit = false;
let mapSize: { width: number; height: number } | null = null;

/** Span di model cocok dengan teks hanya kalau peta tidak usang dan project belum diubah sejak dikompilasi. */
const linked = () => result?.model != null && compiledVersion === version;

// ------------------------------------------------------------------ Tata letak

const narrowQuery = window.matchMedia('(max-width: 47.99rem)');
let spaces = { left: GAP, right: GAP, top: GAP, bottom: GAP };

/**
 * Ruang yang tertutup panel mengambang, supaya isi kanvas dan "pas ke layar" tidak berada di bawahnya.
 * --left-space/--right-space dipakai CSS untuk menaruh kapsul level, kapsul tampilan, dan keterangan
 * di sumbu tengah ruang yang bebas.
 */
function updateSpaces() {
	const area = canvasArea.getBoundingClientRect();
	if (area.width === 0) return;
	const narrow = narrowQuery.matches;
	const pad = narrow ? 8 : GAP;
	let left = pad;
	let right = pad;
	let top = pad;
	/** Ruang kanan untuk baris atas: kepala panel rincian tetap ada di sana walau panelnya terlipat. */
	let topRight = pad;
	let barTop = narrow ? 8 : 20;
	if (!narrow) {
		if (workspace.dataset.code !== 'closed') left = codePanel.getBoundingClientRect().right - area.left + GAP;
		const side = sidePanel.getBoundingClientRect();
		if (side.width > 0) {
			topRight = area.right - side.left + GAP;
			// Terlipat atau belum ada peta: panel tinggal baris kepalanya di pojok kanan atas.
			const headOnly = sidePanel.dataset.collapsed === 'true' || canvasArea.dataset.map === 'none';
			if (headOnly) {
				top = side.bottom - area.top + 8;
				// Kapsul level tidak muat di samping kepala panel: turun ke bawahnya dan memakai lebar penuh.
				if (area.width - left - topRight < MIN_LEVELS_WIDTH) {
					topRight = pad;
					barTop = top;
				}
			} else right = topRight;
		}
	}
	canvasArea.style.setProperty('--left-space', `${left}px`);
	canvasArea.style.setProperty('--right-space', `${right}px`);
	canvasArea.style.setProperty('--top-right-space', `${topRight}px`);
	canvasArea.style.setProperty('--bar-top', `${barTop}px`);
	const bar = mapTop.getBoundingClientRect();
	if (bar.height > 0) top = Math.max(top, bar.bottom - area.top + 8);
	const controls = viewControls.getBoundingClientRect();
	const bottom = controls.height > 0 ? area.bottom - controls.top + 8 : pad;
	spaces = { left, right, top, bottom };
}

function freeArea(): Rect {
	const w = canvas.clientWidth;
	const h = canvas.clientHeight;
	return {
		left: spaces.left,
		top: spaces.top,
		width: Math.max(w - spaces.left - spaces.right, 0),
		height: Math.max(h - spaces.top - spaces.bottom, 0),
	};
}

const zoomLevel = $('zoom-level');
const panzoom = createPanZoom({
	viewport: canvas,
	world: $('world'),
	content: () => mapSize,
	freeArea,
	onZoom(scale) {
		zoomLevel.textContent = `${Math.round(scale * 100)}%`;
	},
});

/** Pas ke layar; ditunda kalau kanvas sedang tersembunyi (tab Kode di layar sempit). */
function fitView() {
	if (canvas.clientWidth === 0) {
		pendingFit = true;
		return;
	}
	pendingFit = false;
	updateSpaces();
	panzoom.fit();
}

new ResizeObserver(() => updateSpaces()).observe(canvasArea);
new ResizeObserver(() => updateSpaces()).observe(sidePanel);

// ------------------------------------------------------------------ Peta

const side = setupSidePanel({ onLayout: () => updateSpaces() });
const map = createZoomMap(
	{
		root: workspace,
		stage,
		routes: $('routes'),
		flows: $('flows'),
		levelButtons: [...document.querySelectorAll<HTMLButtonElement>('.levels .zm-level')],
	},
	{
		uid: 'ed',
		level: 2,
		onSelect(id) {
			// Rincian tetap bisa dibuka selama peta usang: isinya dari model yang sedang tampil.
			showDetail(id);
			side.show('detail');
			side.expand();
			// Tautan peta → teks. Mati selama peta usang, karena span-nya tidak lagi cocok dengan teks.
			if (!linked()) return;
			const span = shown?.nodes.find((n) => n.id === id)?.span;
			if (span) goTo(span.file, span.line, span.col, false);
		},
		onRender({ width, height, cause }) {
			mapSize = { width, height };
			side.setCounts({
				flows: shown?.flows?.length ?? 0,
				routes: $('routes').querySelectorAll('.zm-route').length,
			});
			if (cause === 'level') fitView();
			// Membuka elemen bisa membuat peta melebar ke bawah panel; pandangan hanya diatur ulang kalau itu terjadi.
			else if (cause === 'toggle' && canvas.clientWidth > 0) {
				updateSpaces();
				panzoom.fitIfOverflowing();
			}
		},
	},
);

/** Elemen yang rinciannya tampil di panel kanan: kotak yang terakhir diklik atau elemen tempat kursor berada. */
let detailId: string | null = null;
function showDetail(id: string | null) {
	detailId = id;
	renderDetail($('detail'), shown?.nodes.find((n) => n.id === id) ?? null);
}

$('zoom-in').addEventListener('click', () => panzoom.zoomBy(1.2));
$('zoom-out').addEventListener('click', () => panzoom.zoomBy(1 / 1.2));
$('fit').addEventListener('click', () => fitView());

// ------------------------------------------------------------------ Masalah

const problemsPanel = $('problems-panel');
const problemsToggle = $<HTMLButtonElement>('problems-toggle');
/** Daftar masalah terbuka selama ada isinya, kecuali pengguna menutupnya dari bilah status. */
let problemsOpen = true;
let problemCount = 0;

function syncProblemsPanel() {
	const open = problemCount > 0 && problemsOpen;
	problemsPanel.hidden = !open;
	problemsToggle.disabled = problemCount === 0;
	problemsToggle.setAttribute('aria-expanded', String(open));
}

/** `diagnostics` null: compiler belum jalan. `text` menimpa ringkasan (dipakai saat compiler gagal dimuat). */
function showProblems(diagnostics: CompileResult['diagnostics'] | null, text?: string) {
	renderProblems(problems, diagnostics, (d) => goTo(d.file, d.line, d.col, true), project.files.length > 1);
	const summary = problemSummary(diagnostics);
	$('problems-summary').textContent = text ?? summary.text;
	problemsToggle.dataset.state = text ? 'waiting' : summary.state;
	problemCount = diagnostics?.length ?? 0;
	syncProblemsPanel();
}

problemsToggle.addEventListener('click', () => {
	problemsOpen = !problemsOpen;
	syncProblemsPanel();
});

// ------------------------------------------------------------------ Kompilasi

const canvasState = createCanvasState({
	reload: () => location.reload(),
	loadExample: () => topbar.requestExample(),
});

function recompile() {
	if (!compilerReady) return;
	result = compile(project.entry, fileMap(project));
	compiledVersion = version;
	showFileDiagnostics();
	showProblems(result.diagnostics);
	files.render();

	const errors = result.diagnostics.filter((d) => d.severity === 'error').length;
	if (result.model) {
		shown = result.model;
		map.setModel(result.model);
	}
	const hasMap = shown !== null && shown.nodes.length > 0;
	if (!hasMap && errors > 0) canvasState.show({ kind: 'no-model', errors });
	else if (!hasMap) canvasState.show({ kind: 'empty', blank: isBlank() });
	else canvasState.show({ kind: 'map' });
	canvasState.stale(hasMap && !result.model ? errors : 0);
	stage.hidden = !hasMap;
	canvasArea.dataset.map = hasMap ? 'shown' : 'none';
	updateSpaces();
	// Peta yang baru pertama kali tampil (saat dibuka, setelah dokumen kosong, atau setelah muat contoh)
	// mulai dari Z2 dan pas ke layar. Setelah itu pandangan hanya berubah karena pengguna.
	if (!hasMap) fitted = false;
	else if (!fitted) {
		fitted = true;
		map.setLevel(2);
	}
	// Isi rincian mengikuti model baru; elemen yang sudah dihapus dilepas.
	showDetail(shown?.nodes.some((n) => n.id === detailId) ? detailId : null);
	syncCurrent();
}

let timer: ReturnType<typeof setTimeout> | undefined;
function schedule() {
	clearTimeout(timer);
	timer = setTimeout(recompile, AUTO_DELAY);
}

/** Tautan teks → peta: kotak elemen tempat kursor berada ditandai. Tidak membuka node. */
function syncCurrent() {
	if (!linked() || !shown) {
		map.setCurrent(null);
		return;
	}
	const at = offsetToLineCol(editor.view.state.doc, editor.view.state.selection.main.head);
	const id = nodeAt(shown, at, project.active);
	map.setCurrent(id);
	// Kursor di luar semua elemen tidak mengosongkan rincian yang sedang dibaca.
	if (id !== null) showDetail(id);
}

// ------------------------------------------------------------------ Panel dan editor

const code = setupCodePanel({
	workspace,
	storage,
	onLayout: () => updateSpaces(),
	onAutoUpdate: (on) => {
		if (on) schedule();
	},
	onRun: () => recompile(),
});

const editor = createEditor({
	parent: $('editor'),
	name: project.active,
	doc: fileOf(project, project.active)!.text,
	onChange(text) {
		fileOf(project, project.active)!.text = text;
		changed();
	},
	onCursor: () => syncCurrent(),
	onRun: () => {
		clearTimeout(timer);
		recompile();
	},
});

// ------------------------------------------------------------------ File

const isBlank = () => project.files.every((f) => f.text.trim() === '');

/** Project berubah: simpan, lalu perbarui peta (langsung, atau setelah jeda kalau `debounce`). */
function changed(debounce = true) {
	version++;
	saveProject(storage, project);
	if (debounce) {
		if (code.autoUpdate()) schedule();
		return;
	}
	// Perubahan struktur (file baru, nama, file utama, hapus) langsung terlihat di daftar file.
	files.render();
	if (code.autoUpdate()) {
		clearTimeout(timer);
		recompile();
	}
}

/** Garis bawah di editor hanya untuk diagnostik milik file yang sedang dibuka. */
function showFileDiagnostics() {
	editor.showDiagnostics(result?.diagnostics.filter((d) => d.file === project.active) ?? []);
}

function openFile(name: string) {
	const file = fileOf(project, name);
	if (!file || name === project.active) return;
	project.active = name;
	storage.set('active', name);
	editor.open(name, file.text);
	showFileDiagnostics();
	files.render();
	syncCurrent();
}

/** Buka `file` kalau belum, lalu pindahkan kursor ke baris/kolom compiler. */
function goTo(file: string, line: number, col: number, focus: boolean) {
	if (!fileOf(project, file)) return;
	openFile(file);
	editor.moveTo(line, col, focus);
}

const files = setupFiles({
	project: () => project,
	loaded: () => result?.files ?? null,
	onOpen: openFile,
	onNew() {
		const name = freshName(project);
		project.files.push({ name, text: '' });
		openFile(name);
		changed(false);
		files.editName();
	},
	onRename(from, to) {
		fileOf(project, from)!.name = to;
		if (project.entry === from) project.entry = to;
		if (project.active === from) project.active = to;
		editor.rename(from, to);
		changed(false);
	},
	onEntry(name) {
		project.entry = name;
		// File utama baru bisa menghasilkan peta yang sama sekali berbeda, jadi pandangan diatur ulang.
		fitted = false;
		changed(false);
	},
	onDelete(name) {
		if (project.files.length < 2) return;
		const rest = project.files.filter((f) => f.name !== name);
		if (project.entry === name) project.entry = rest[0].name;
		if (project.active === name) openFile(project.entry);
		project.files = rest;
		editor.forget(name);
		changed(false);
	},
});

setupMenu($('file-menu-btn'), $('file-menu'));
setupMenu($('app-menu-btn'), $('app-menu'));

const topbar = setupTopbar({
	storage,
	activeFile: () => fileOf(project, project.active)!,
	isBlank,
	loadExample() {
		clearTimeout(timer);
		project = { ...EXAMPLE, files: EXAMPLE.files.map((f) => ({ ...f })) };
		editor.forget();
		editor.open(project.active, fileOf(project, project.active)!.text);
		version++;
		saveProject(storage, project);
		fitted = false;
		files.render();
		recompile();
	},
});

setupTabs({
	app,
	onShowMap() {
		updateSpaces();
		if (pendingFit) fitView();
	},
});
files.render();
showProblems(null);
canvasState.show({ kind: 'loading' });
stage.hidden = true;
canvasArea.dataset.map = 'none';
updateSpaces();

loadCompiler()
	.then(() => {
		compilerReady = true;
		recompile();
	})
	.catch((err: unknown) => {
		const reason = err instanceof Error ? err.message : String(err);
		canvasState.show({ kind: 'failed', reason: reason.replace(/\.$/, '') });
		showProblems(null, 'Masalah muncul setelah compiler dimuat.');
	});
