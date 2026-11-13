// Panel "Rincian": tab Elemen, Alur, dan Panah. Dilipat/dibuka di layar lebar, lembar dari bawah di layar sempit.

export interface SidePanelOptions {
	onLayout(): void;
}

export type SideTab = 'detail' | 'flows' | 'routes';

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;

export interface SidePanel {
	/** Membuka panel yang terlipat di layar lebar. Lembar di layar sempit tidak dibuka, supaya peta tidak tertutup. */
	expand(): void;
	show(tab: SideTab): void;
	/** Jumlah alur dan panah di peta yang sedang tampil. Tab Alur disembunyikan kalau model tidak punya alur. */
	setCounts(counts: { flows: number; routes: number }): void;
}

export function setupSidePanel(o: SidePanelOptions): SidePanel {
	const panel = $('side-panel');
	const toggle = $<HTMLButtonElement>('side-toggle');
	const openSheet = $<HTMLButtonElement>('side-open');
	const closeSheet = $<HTMLButtonElement>('side-close');

	// Di layar yang tidak terlalu lebar, panel mulai terlipat supaya peta tetap punya ruang.
	const setCollapsed = (collapsed: boolean) => {
		panel.dataset.collapsed = String(collapsed);
		toggle.setAttribute('aria-expanded', String(!collapsed));
		const label = collapsed ? 'Buka rincian' : 'Lipat rincian';
		toggle.setAttribute('aria-label', label);
		toggle.title = label;
		o.onLayout();
	};
	setCollapsed(window.innerWidth < 1200);
	toggle.addEventListener('click', () => setCollapsed(panel.dataset.collapsed !== 'true'));

	const setSheet = (open: boolean) => {
		panel.dataset.sheet = open ? 'open' : 'closed';
		openSheet.setAttribute('aria-expanded', String(open));
	};
	openSheet.addEventListener('click', () => {
		setSheet(true);
		closeSheet.focus();
	});
	closeSheet.addEventListener('click', () => {
		setSheet(false);
		openSheet.focus();
	});
	panel.addEventListener('keydown', (ev) => {
		if (ev.key === 'Escape' && panel.dataset.sheet === 'open') {
			setSheet(false);
			openSheet.focus();
		}
	});
	setSheet(false);

	// Tab
	const tabs: Record<SideTab, { tab: HTMLButtonElement; panel: HTMLElement }> = {
		detail: { tab: $('side-tab-detail'), panel: $('panel-detail') },
		flows: { tab: $('side-tab-flows'), panel: $('flows-section') },
		routes: { tab: $('side-tab-routes'), panel: $('panel-routes') },
	};
	const order = Object.keys(tabs) as SideTab[];
	let current: SideTab = 'detail';

	const select = (which: SideTab, focus: boolean) => {
		current = which;
		for (const key of order) {
			const on = key === which;
			tabs[key].tab.setAttribute('aria-selected', String(on));
			tabs[key].tab.tabIndex = on ? 0 : -1;
			tabs[key].panel.hidden = !on;
		}
		if (focus) tabs[which].tab.focus();
	};
	for (const key of order) {
		tabs[key].tab.addEventListener('click', () => select(key, false));
		tabs[key].tab.addEventListener('keydown', (ev) => {
			const shown = order.filter((k) => !tabs[k].tab.hidden);
			const at = shown.indexOf(key);
			let next: SideTab;
			if (ev.key === 'ArrowRight') next = shown[(at + 1) % shown.length];
			else if (ev.key === 'ArrowLeft') next = shown[(at - 1 + shown.length) % shown.length];
			else if (ev.key === 'Home') next = shown[0];
			else if (ev.key === 'End') next = shown[shown.length - 1];
			else return;
			ev.preventDefault();
			select(next, true);
		});
	}
	select(current, false);

	return {
		expand() {
			if (panel.dataset.collapsed === 'true') setCollapsed(false);
		},
		show: (tab) => select(tab, false),
		setCounts({ flows, routes }) {
			tabs.flows.tab.hidden = flows === 0;
			$('flows-count').textContent = flows ? String(flows) : '';
			$('routes-count').textContent = routes ? String(routes) : '';
			if (flows === 0 && current === 'flows') select('detail', false);
		},
	};
}
