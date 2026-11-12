/// <reference types="vite/client" />

interface ImportMetaEnv {
	/** Alamat situs docs dim. Kalau kosong, tautan Dokumentasi tidak ditampilkan. */
	readonly VITE_DOCS_URL?: string;
}

interface ImportMeta {
	readonly env: ImportMetaEnv;
}
