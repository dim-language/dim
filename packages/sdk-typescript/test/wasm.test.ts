import { expect, test } from 'bun:test';
import { readFileSync, readdirSync } from 'node:fs';
import { compileProject, createMap, formatFile, initDim, modelSchema, projectDeployment, type MapView } from '../src/index.ts';

const shop = new URL('./fixtures/shop/', import.meta.url);
// Fixture dari apps/docs/examples/shop.
const files = Object.fromEntries(readdirSync(shop).map((name) => [name, readFileSync(new URL(name, shop), 'utf8')]));

test('the compiled WASM builds the shop map view and its state changes', async () => {
	await initDim();
	const compiled = compileProject('main.dim', files);
	expect(compiled.diagnostics).toEqual([]);
	expect(compiled.files).toEqual(['main.dim', 'payment.dim', 'shop.dim', 'dim.config']);
	const model = compiled.model!;
	expect(model.version).toBe('0.6');
	expect(model.spans?.elements['shop.api']?.file).toBe('shop.dim');
	expect(model.elements.find((e) => e.id === 'shop.db')).toMatchObject({ kind: 'container', role: 'database' });

	const map = createMap(model);
	try {
		// Z2: sistem terbuka.
		const z2: MapView = { expanded: ['payment', 'shop'], flow: 'checkout', pinned: null };
		const view = map.view(z2, 'id');
		const db = view.routes.findIndex((r) => r.from === 'API' && r.to === 'Postgres');
		expect(view.routes[db].meta).toBe('write, read · kirim Order, RefundId · ambil Order · 3 relasi');
		expect(view.edges[db]).toMatchObject({ inFlow: true, hot: true });
		expect(view.edges[db].path).toMatch(/^M/);
		expect(view.flow?.title).toBe('Langkah Checkout');
		// Cabang `alt` tetap tampil walau tinggal satu `case`, dengan judulnya sebelum langkahnya.
		expect(view.flow?.steps.map((s) => s.number)).toEqual(['1', '2', '3', '4a', '4a.1']);
		expect(view.flow?.steps[3]).toMatchObject({ route: null, depth: 0, meta: 'pilihan · Payment succeeded' });
		expect(view.flow?.hidden).toStartWith('5 langkah tidak tampil');
		expect(map.view(z2, 'en').flows[0].steps).toBe('9 steps');

		// Tampilan dari `style` di dim.config.
		const box = (id: string) => view.boxes.find((b) => b.rect.id === id)!;
		expect(box('shop.web')).toMatchObject({ icon: 'browser', background: 'blue', external: false });
		expect(box('shop.db')).toMatchObject({ icon: 'database', background: 'info' });
		expect(box('payment')).toMatchObject({ external: true, kindLabel: 'Sistem eksternal' });

		// Transisi keadaan berjalan di Rust; JSON-nya bolak-balik apa adanya.
		const pinned = map.pin(z2, db);
		expect(pinned).toEqual({ ...z2, pinned: db });
		expect(map.selectFlow(pinned, 'checkout')).toEqual({ ...z2, flow: null });
		const zoomed = map.atZoom(z2, 3);
		expect(zoomed.changed).toBe(true);
		expect(zoomed.state.expanded.length).toBeGreaterThan(2);
		expect(map.visible(z2, 'shop.api.orders')).toBe('shop.api');
		expect(map.box('shop')).toMatchObject({ id: 'shop', region: true });
		expect(map.box('shop.api.orders.order#total')).toMatchObject({ member: 'shop.api.orders.order', field: 'total' });
	} finally {
		map.free();
	}
});

test('WASM compiler and formatter report positioned errors', async () => {
	await initDim();
	const entry = 'main.dim';
	const missing = compileProject(entry, {});
	expect(missing.model).toBeNull();
	expect(missing.files).toEqual([]);
	expect(missing.diagnostics[0].messageId).toContain(entry);
	expect(missing.diagnostics).toMatchObject([{ code: 'E601', file: entry, line: 1, col: 1 }]);
	// Tanpa dim.config: E101.
	expect(compileProject(entry, { [entry]: 'dim "0.6";\n' }).diagnostics.map((d) => d.code)).toEqual(['E101']);
	const config = { 'dim.config': 'dim "0.6";\n' };
	expect(compileProject(entry, { ...config, [entry]: 'dim "0.6";\n' }).model?.elements).toEqual([]);

	const bad = compileProject(entry, { ...config, [entry]: 'dim "0.6";\nsystem a "Tokó 🛒";\nr: a -> nope { op use; }\n' });
	expect(bad.model).toBeNull();
	expect(bad.diagnostics).toMatchObject([{ code: 'E208', file: entry, line: 3, col: 9, endCol: 13 }]);

	const source = 'dim "0.6";\nsystem shop "Shop"{container api "API"{role service;}}';
	const formatted = formatFile(entry, source);
	expect(formatted.diagnostics).toEqual([]);
	expect(formatted.text).not.toBe(source);
	expect(formatFile(entry, formatted.text!)).toEqual(formatted);
	expect(formatFile(entry, 'system shop {')).toMatchObject({
		text: null,
		diagnostics: [{ code: 'E001', file: entry, severity: 'error' }],
	});
});

test('the model schema comes from Rust', async () => {
	await initDim();
	const schema = modelSchema() as { title?: string; required?: string[] };
	expect(schema).toEqual(JSON.parse(readFileSync(new URL('../wasm/model.schema.json', import.meta.url), 'utf8')));
	expect(schema.required).toContain('elements');
	expect(JSON.stringify(schema)).toContain('"protocol"');
});

test('diagnostics are in English, with the Indonesian text in messageId', async () => {
	await initDim();
	const { model, diagnostics } = compileProject('main.dim', {
		'dim.config': 'dim "0.6";',
		'main.dim': 'dim "0.6";\nperson a "A"\n',
	});
	expect(model).toBeNull();
	expect(diagnostics[0].code).toBe('E001');
	expect(diagnostics[0].message).toContain('missing `;`');
	expect(diagnostics[0].messageId).toContain('`;` hilang');
});

test('the Rust model reader rejects duplicate IDs before laying out a map', async () => {
	await initDim();
	const model = compileProject('main.dim', files).model!;
	expect(() => createMap({ ...model, elements: [...model.elements, model.elements[0]] }))
		.toThrow('Model contains duplicate element IDs');
});

test('record field metadata survives formatting and compilation', async () => {
	await initDim();
	const compile = (source: string) => compileProject('main.dim', { ...files, 'shop.dim': source });
	const source = files['shop.dim'].replace('field reason: string;',
		'field reason: string "Why" { meta { "acmeGenerator": { "scale": 2, "flags": [true, null] } } }');
	const formatted = formatFile('shop.dim', source).text!;
	expect(formatFile('shop.dim', formatted).text).toBe(formatted);
	for (const text of [source, formatted]) {
		const result = compile(text);
		expect(result.diagnostics).toEqual([]);
		const record = result.model!.elements.find(e => e.id.endsWith('.paymentError'));
		expect(record).toMatchObject({ fields: [
			{ id: 'reason', description: 'Why', meta: { 'acmeGenerator': { scale: 2, flags: [true, null] } } },
			{ id: 'retryable' },
		] });
	}
	for (const bad of ['meta { "x": }', 'meta {} meta {}', 'description "oops";']) {
		expect(compile(files['shop.dim'].replace('field reason: string;', 'field reason: string { ' + bad + ' }'))
			.diagnostics.some(d => d.code === 'E009')).toBe(true);
	}
});

test('Lean bindings compile without loading any proof files', async () => {
	await initDim();
	const result = compileProject('verification.dim', {
		'dim.config': 'dim "0.6";',
		'main.dim': 'dim "0.6"; system shop "Shop";',
		'verification.dim': 'dim "0.6"; import "main.dim"; extend shop { verify lean "proofs/Shop.lean"; }',
	});
	expect(result.diagnostics).toEqual([]);
	expect(result.model?.elements[0]?.verify?.lean).toBe('proofs/Shop.lean');
});

test('formatting amendments preserves replacements and removes old infra edges', async () => {
	await initDim();
	const entry = 'next.dim';
	const project = {
		'dim.config': 'dim "0.6";',
		'base.dim': `dim "0.6";
system shop "Shop" {
  container web "Web" { role app; }
  container api "API" { role service; }
  send: web -> api { op call; }
}
environment prod "Prod" {
  node zone "Zone" {
    infra proxy "Proxy" { role apiGateway; }
    route: proxy -> svc { op call; }
    deploy ui shop.web { replicas 1; }
    deploy svc shop.api { replicas 1; }
  }
}`,
	};
	const source = `dim "0.6"; amends "base.dim"; remove shop.api;
extend shop { container api "Replacement" { role service; } }
extend prod.zone { deploy replacement shop.api { replicas 1; } }`;
	const compile = (text: string) => {
		const result = compileProject(entry, { ...project, [entry]: text });
		expect(result.diagnostics).toEqual([]);
		const { spans, ...model } = result.model!;
		expect(spans?.environments['prod.zone.svc']).toBeUndefined();
		expect(spans?.relations.route).toBeUndefined();
		return model;
	};
	const before = compile(source);
	expect(before.relations).toEqual([]);
	const env = before.environments[0];
	expect(env.elements?.map((e) => e.id)).toEqual(['zone', 'zone.proxy', 'zone.ui', 'zone.replacement']);
	expect(env.relations ?? []).toEqual([]);
	const formatted = formatFile(entry, source);
	expect(formatted.diagnostics).toEqual([]);
	expect(compile(formatted.text!)).toEqual(before);
	expect(formatFile(entry, formatted.text!)).toEqual(formatted);
});

test('WASM projects shop placements and lifts original relation IDs to closed nodes', async () => {
	await initDim();
	const model = compileProject('main.dim', files).model!;
	const full = projectDeployment(model, 'production');
	expect(full.maxDepth).toBe(2);
	expect(full.boxes.find(b => b.rect.id === 'aws.cluster.apiPods')).toMatchObject({container: 'shop.api', replicas: 3});
	expect(full.routes.find(r => r.edge.from === 'aws.cdn')?.edge.sources).toEqual(['infra:serveWeb']);
	const grouped = projectDeployment(model, 'production', ['aws']);
	const db = grouped.routes.find(r => r.edge.from === 'aws.cluster' && r.edge.to === 'aws.rds')!;
	expect(db.edge.sources).toContain('selectOrder');
	expect(db.path).toStartWith('M');
	expect(() => projectDeployment(model, 'unknown')).toThrow('unknown environment');
});
