// Panel "Rincian" (elemen terpilih, alur, panah): dilipat/dibuka di layar lebar, lembar dari bawah di layar sempit.

export interface SidePanelOptions {
	onLayout(): void;
}

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;

export interface SidePanel {
	/** Membuka panel yang terlipat di layar lebar. Lembar di layar sempit tidak dibuka, supaya peta tidak tertutup. */
	expand(): void;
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
		toggle.textContent = collapsed ? 'Buka' : 'Lipat';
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

	return {
		expand() {
			if (panel.dataset.collapsed === 'true') setCollapsed(false);
		},
	};
}
