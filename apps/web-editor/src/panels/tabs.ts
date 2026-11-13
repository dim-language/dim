// Layar sempit (< 768px): tab Kode dan Peta. Di layar lebar keduanya tampil bersamaan, jadi
// peran ARIA tab/tabpanel hanya dipasang selama layarnya sempit.

export interface TabsOptions {
	app: HTMLElement;
	/** Dipanggil saat tab Peta mulai terlihat (ukuran kanvas baru bisa diukur). */
	onShowMap(): void;
}

export type Tab = 'kode' | 'peta';

const NARROW = '(max-width: 47.99rem)';

export function setupTabs(o: TabsOptions): void {
	const tabs: Record<Tab, { tab: HTMLButtonElement; panel: HTMLElement }> = {
		kode: { tab: document.getElementById('tab-kode') as HTMLButtonElement, panel: document.getElementById('code-panel')! },
		peta: { tab: document.getElementById('tab-peta') as HTMLButtonElement, panel: document.getElementById('canvas-area')! },
	};
	const media = window.matchMedia(NARROW);
	// Aksi aplikasi (menu Lainnya, Unduh) tinggal di kepala panel Rincian; di layar sempit panel itu
	// jadi lembar yang biasanya tertutup, jadi aksinya dipindahkan ke bilah tab.
	const actions = document.getElementById('app-actions')!;
	const homes = { narrow: document.getElementById('narrow-bar')!, wide: document.getElementById('side-head')! };

	const select = (which: Tab, focus: boolean) => {
		o.app.dataset.tab = which;
		for (const [key, { tab }] of Object.entries(tabs) as [Tab, (typeof tabs)[Tab]][]) {
			const on = key === which;
			tab.setAttribute('aria-selected', String(on));
			tab.tabIndex = on ? 0 : -1;
		}
		if (focus) tabs[which].tab.focus();
		if (which === 'peta') o.onShowMap();
	};

	const applyRoles = () => {
		for (const { tab, panel } of Object.values(tabs)) {
			if (media.matches) {
				panel.setAttribute('role', 'tabpanel');
				panel.setAttribute('aria-labelledby', tab.id);
			} else {
				panel.removeAttribute('role');
				panel.setAttribute('aria-labelledby', panel.id === 'code-panel' ? 'code-title' : 'map-title');
			}
		}
		const home = media.matches ? homes.narrow : homes.wide;
		if (actions.parentElement !== home) home.append(actions);
		if (!media.matches) o.onShowMap();
	};

	for (const [key, { tab }] of Object.entries(tabs) as [Tab, (typeof tabs)[Tab]][]) {
		tab.addEventListener('click', () => select(key, false));
		tab.addEventListener('keydown', (ev) => {
			const next: Tab | null =
				ev.key === 'Home' ? 'kode' : ev.key === 'End' ? 'peta' : ev.key === 'ArrowLeft' || ev.key === 'ArrowRight' ? (key === 'kode' ? 'peta' : 'kode') : null;
			if (next) {
				ev.preventDefault();
				select(next, true);
			}
		});
	}
	media.addEventListener('change', applyRoles);
	applyRoles();
	select('peta', false);
}
