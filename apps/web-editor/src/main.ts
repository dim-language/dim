// Editor web dim: teks adalah sumber kebenaran, peta zoom adalah tampilannya.
// File ini hanya merangkai modul: editor, compiler, peta, kanvas, dan panel.

import '@fontsource/source-sans-3/400.css';
import '@fontsource/source-sans-3/600.css';
import '@fontsource/source-serif-4/600.css';
import '@fontsource/ibm-plex-mono/400.css';
import '@fontsource/ibm-plex-mono/600.css';
import '@dim/zoom-map/map.css';
import './styles/tokens.css';
import './styles/app.css';

import { createZoomMap, type DimModel } from '@dim/zoom-map';
import example from '../../../examples/editor/toko.dim?raw';
import { createPanZoom, type Rect } from './canvas/panzoom';
import { compile, loadCompiler, type CompileResult } from './compiler';
import { createEditor } from './editor/setup';
import { createCanvasState } from './panels/canvas-state';
import { setupCodePanel } from './panels/code-panel';
import { renderDetail } from './panels/detail';
import { renderProblems } from './panels/problems';
import { setupSidePanel } from './panels/side-panel';
import { setupTabs } from './panels/tabs';
import { setupTopbar } from './panels/topbar';
import { nodeAt, offsetToLineCol } from './positions';
import { createStorage } from './storage';

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;

const AUTO_DELAY = 250;
const GAP = 16;

const storage = createStorage();
const app = $('app');
const workspace = $('workspace');
const canvasArea = $('canvas-area');
const canvas = $('canvas');
const stage = $('stage');
const codePanel = $('code-panel');
const sidePanel = $('side-panel');
const problems = $('problems');

// ------------------------------------------------------------------ Keadaan

/** Hasil kompilasi terakhir dan teks yang dikompilasi. */
let result: CompileResult | null = null;
let compiledText: string | null = null;
/** Model valid terakhir; peta menahannya selama teks error. */
let shown: DimModel | null = null;
let compilerReady = false;
let fitted = false;
let pendingFit = false;
let mapSize: { width: number; height: number } | null = null;

/** Span di model cocok dengan teks hanya kalau peta tidak usang dan teks belum diubah sejak dikompilasi. */
const linked = () => result?.model != null && compiledText === editor.getText();

// ------------------------------------------------------------------ Tata letak

const narrowQuery = window.matchMedia('(max-width: 47.99rem)');
let spaces = { left: GAP, right: GAP, top: GAP, bottom: GAP };

/**
 * Ruang yang tertutup panel mengambang, supaya isi kanvas dan "pas ke layar" tidak berada di bawahnya.
 * --left-space/--right-space dipakai CSS untuk skala level dan keterangan di tengah kanvas.
 */
function updateSpaces() {
	const area = canvasArea.getBoundingClientRect();
	if (area.width === 0) return;
	const narrow = narrowQuery.matches;
	const pad = narrow ? 8 : GAP;
	let left = pad;
	let right = pad;
	// Kotak Tampilan (dan tombol lembar di layar sempit) menempati bawah kanvas.
	const controls = document.querySelector('.view-controls')!.getBoundingClientRect();
	let bottom = controls.height > 0 ? area.bottom - controls.top + 8 : pad;
	if (!narrow) {
		if (workspace.dataset.code !== 'closed') left = codePanel.getBoundingClientRect().right - area.left + GAP;
		const side = sidePanel.getBoundingClientRect();
		// Panel terbuka menutup sisi kanan; yang terlipat hanya sebaris di pojok bawah.
		// Lebar 0 berarti panel disembunyikan karena belum ada peta.
		if (side.width > 0) {
			if (sidePanel.dataset.collapsed === 'true') bottom = area.bottom - side.top + 8;
			else right = area.right - side.left + GAP;
		}
	}
	canvasArea.style.setProperty('--left-space', `${left}px`);
	canvasArea.style.setProperty('--right-space', `${right}px`);
	const top = document.querySelector('.map-top')!.getBoundingClientRect().bottom - area.top + 8;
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

const panzoom = createPanZoom({ viewport: canvas, world: $('world'), content: () => mapSize, freeArea });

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
const flowsSection = $('flows-section');
const map = createZoomMap(
	{
		root: workspace,
		stage,
		routes: $('routes'),
		flows: $('flows'),
		levelButtons: [...document.querySelectorAll<HTMLButtonElement>('.map-bar .zm-level')],
	},
	{
		uid: 'ed',
		level: 2,
		onSelect(id) {
			// Rincian tetap bisa dibuka selama peta usang: isinya dari model yang sedang tampil.
			showDetail(id);
			side.expand();
			// Tautan peta → teks. Mati selama peta usang, karena span-nya tidak lagi cocok dengan teks.
			if (!linked()) return;
			const span = shown?.nodes.find((n) => n.id === id)?.span;
			if (span) editor.moveTo(span.line, span.col, false);
		},
		onRender({ width, height, cause }) {
			mapSize = { width, height };
			flowsSection.hidden = !(shown?.flows?.length ?? 0);
			if (cause === 'level') fitView();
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

// ------------------------------------------------------------------ Kompilasi

const canvasState = createCanvasState({
	reload: () => location.reload(),
	loadExample: () => topbar.requestExample(),
});

function recompile() {
	if (!compilerReady) return;
	const text = editor.getText();
	result = compile(text);
	compiledText = text;
	editor.showDiagnostics(result.diagnostics);
	renderProblems(problems, result.diagnostics, (d) => editor.moveTo(d.line, d.col, true));

	const errors = result.diagnostics.filter((d) => d.severity === 'error').length;
	if (result.model) {
		shown = result.model;
		map.setModel(result.model);
	}
	const hasMap = shown !== null && shown.nodes.length > 0;
	if (!hasMap && errors > 0) canvasState.show({ kind: 'no-model', errors });
	else if (!hasMap) canvasState.show({ kind: 'empty', blank: text.trim() === '' });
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
	const id = nodeAt(shown, at);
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
	doc: storage.get('doc') ?? example,
	onChange(text) {
		storage.set('doc', text);
		if (code.autoUpdate()) schedule();
	},
	onCursor: () => syncCurrent(),
	onRun: () => {
		clearTimeout(timer);
		recompile();
	},
});

const topbar = setupTopbar({
	storage,
	getText: () => editor.getText(),
	loadExample() {
		clearTimeout(timer);
		editor.setText(example);
		fitted = false;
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
renderProblems(problems, null, () => {});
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
		renderProblems(problems, [], () => {});
		problems.firstElementChild!.textContent = 'Daftar masalah muncul setelah compiler dimuat.';
	});
