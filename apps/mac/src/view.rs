//! Jendela utama: kanvas peta yang memenuhi jendela, dengan panel mengambang di atasnya.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use dim::model::{Model, SpanOut};
use dim_map::layout::{CARD_HEAD, HEADER};
use dim_map::scene::{BoxKind, Scene, scene};
use dim_map::{LEVELS, Tree};
use gpui::{
    App, ClickEvent, Context, Div, ElementId, Entity, EntityInputHandler, FocusHandle, Focusable, FontWeight,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PathPromptOptions, PinchEvent, Pixels, Point,
    PromptLevel, ScrollDelta, ScrollHandle, ScrollWheelEvent, SharedString, Stateful, Subscription, Task, Window,
    WindowAppearance, actions, canvas, div, point, prelude::*, px, transparent_black,
};
use gpui_elements::editable_text::actions::{Redo, Undo};
use gpui_elements::editable_text::{EditableTextState, StringStorage, TextChanged, text_area, text_input};
use notify::RecommendedWatcher;

use crate::camera::{Camera, Insets};
use crate::edit;
use crate::paint::{
    CODE_LINE, CODE_SIZE, CodeMark, CodeText, CodeUnderline, Highlight, paint_code, paint_link, paint_logo, paint_scene,
};
use crate::project::{self, Problem};
use crate::syntax;
use crate::theme::{FONT_MONO, FONT_UI, Theme};

actions!(
    dim,
    [
        Quit, OpenFile, NewFile, Save, ToggleCode, ZoomIn, ZoomOut, Fit, Level1, Level2, Level3, Level4, PanLeft,
        PanRight, PanUp, PanDown, Indent, Cancel, Submit
    ]
);

/// Level saat file pertama kali dibuka: sistem beserta container-nya.
const FIRST_LEVEL: u8 = 2;
const SIDE_WIDTH: f32 = 280.0;
const CODE_WIDTH: f32 = 400.0;
/// Editor kode, sama dengan editor web: nomor baris rata kanan di x 40, kode mulai di x 48, baris 20px.
const CODE_GUTTER: f32 = 48.0;
const CODE_NUMBERS: f32 = 40.0;
const CODE_PAD: f32 = 12.0;
const POPOVER_WIDTH: f32 = 264.0;
/// Tinggi toolbar: tombol 28px, jarak dalam 8px, garis tepi 1px.
const TOOLBAR_HEIGHT: f32 = 46.0;
/// Isi file baru: cukup untuk langsung menghasilkan peta.
const STARTER: &str = "person pengguna \"Pengguna\";\nsystem aplikasi \"Aplikasi\" {\n  container web \"Web\";\n}\npengguna -> aplikasi.web \"memakai\";\n";
/// Jarak panel ke tepi jendela; sama dengan `--gutter` di editor web.
const MARGIN: f32 = 12.0;
/// Pointer boleh bergeser sejauh ini dan tetap dihitung klik, bukan geser peta.
const CLICK_SLOP: f32 = 4.0;
const PAN_STEP: f32 = 80.0;

/// Satu file proyek yang sedang dibuka di editor kode.
struct Buffer {
    /// Nama relatif terhadap folder file utama, sama dengan yang dipakai compiler.
    name: String,
    text: Entity<EditableTextState>,
    /// Isi yang terakhir dibaca dari atau ditulis ke disk.
    saved: String,
    /// Isi disk yang berubah saat buffer ini masih punya ketikan belum disimpan. Pengguna yang memilih.
    conflict: Option<String>,
    _changed: Subscription,
}

/// Kotak kecil di atas peta untuk mengedit lewat peta.
enum Popover {
    /// Tambah elemen di dalam `parent` (atau di tingkat teratas). `kinds`: jenis yang boleh; kosong untuk
    /// elemen yang tidak bisa punya isi.
    Add {
        parent: Option<String>,
        kinds: Vec<&'static str>,
        kind: usize,
    },
    /// Nama baru untuk elemen `id`.
    Rename { id: String },
    /// Konfirmasi menghapus elemen `id` beserta isinya dan panah yang menyentuhnya.
    Delete { id: String },
    /// Panah baru dari `from` ke `to`; yang ditanyakan tinggal labelnya.
    Relation { from: String, to: String },
    /// Label baru untuk relasi `edge`.
    Label { edge: String },
}

/// Keadaan file proyek yang dikembalikan oleh Urungkan atau Ulangi.
#[derive(Clone)]
struct Snapshot {
    /// Isi disk per file (`None`: file itu tidak ada). Kosong untuk perubahan yang hanya mengubah teks.
    disk: Vec<(String, Option<String>)>,
    /// Isi editor per file. Untuk perubahan file: hanya file yang punya ketikan belum disimpan.
    typed: Vec<(String, String)>,
    entry: Option<PathBuf>,
}

impl Snapshot {
    fn text(typed: Vec<(String, String)>) -> Snapshot {
        Snapshot {
            disk: Vec::new(),
            typed,
            entry: None,
        }
    }
}

/// Satu perubahan dari peta atau dari aksi file, yang bisa diurungkan dengan `⌘Z` saat fokus di peta.
struct Change {
    /// Kalimat tentang apa yang terjadi, mis. "Admin Panel dihapus."
    label: String,
    before: Snapshot,
    after: Snapshot,
    /// File yang dipindah ke Tong Sampah oleh perubahan ini: nama di proyek dan letaknya di Tong Sampah.
    trashed: Option<(String, PathBuf)>,
}

/// `id` adalah `root` atau berada di dalamnya.
fn within(id: &str, root: &str) -> bool {
    id.strip_prefix(root)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
}

/// Jenis elemen yang boleh berada langsung di dalam elemen berjenis `kind`.
fn child_kinds(kind: Option<&str>) -> Vec<&'static str> {
    match kind {
        None => vec!["system", "person"],
        Some("system") => vec!["container"],
        Some("container") => vec!["component"],
        Some("component") => vec!["code"],
        Some(_) => Vec::new(),
    }
}

struct Drag {
    last: Point<Pixels>,
    travelled: f32,
}

pub struct MapView {
    focus: FocusHandle,
    /// File utama yang sedang dibuka.
    entry: Option<PathBuf>,
    /// File utama tidak terbaca.
    read_error: Option<String>,
    /// Model valid terakhir. Tetap ditampilkan selama teks sedang error.
    model: Option<Model>,
    problems: Vec<Problem>,
    /// Peta berasal dari versi sebelum error yang sekarang.
    stale: bool,

    /// File proyek di editor kode; file utama lebih dulu.
    buffers: Vec<Buffer>,
    /// Buffer yang sedang tampil.
    active: usize,
    code_open: bool,
    /// Pesan tentang aksi yang gagal (simpan, buat file, edit lewat peta).
    alert: Option<String>,
    edited_shown: bool,
    /// Baris aksi file (ganti nama, hapus) sedang terbuka.
    file_menu: bool,
    /// File yang harus jadi tab aktif begitu masuk ke proyek.
    pending_tab: Option<String>,
    /// Gulir baris tab, supaya tab yang baru aktif (mis. file baru) selalu terlihat.
    tab_scroll: ScrollHandle,
    scrolled_tab: Option<String>,
    /// Isi file saat model valid terakhir dikompilasi. Edit lewat peta dihitung dari sini, karena posisi di
    /// model menunjuk ke teks ini, lalu dipindah ke teks yang sedang diketik.
    valid: HashMap<String, String>,
    /// Perubahan dari peta dan aksi file, untuk Urungkan dan Ulangi.
    undo: Vec<Change>,
    redo: Vec<Change>,
    /// Kabar tentang perubahan terakhir, dengan tombol Urungkan. Versi teks saat kabar dibuat: begitu
    /// pengguna mengetik, kabarnya hilang.
    notice: Option<(String, Vec<u16>, bool)>,

    popover: Option<(Popover, Point<Pixels>)>,
    /// Kolom isian di popover.
    input: Entity<EditableTextState>,
    /// Sedang menarik panah dari elemen ini; ujungnya mengikuti pointer.
    connect: Option<String>,
    /// Sedang memilih tujuan untuk memindah elemen ini.
    moving: Option<String>,
    pointer: Point<Pixels>,

    expanded: HashSet<String>,
    flow: Option<String>,
    pinned: Option<usize>,
    hover_route: Option<usize>,
    hover_box: Option<String>,
    scene: Option<Rc<Scene>>,
    level: Option<u8>,

    camera: Camera,
    fit_pending: bool,
    drag: Option<Drag>,
    titled: Option<PathBuf>,
    appearance: Option<WindowAppearance>,

    watched: BTreeSet<PathBuf>,
    watcher: Option<RecommendedWatcher>,
    changes: async_channel::Sender<()>,
    _reload: Task<()>,
}

impl MapView {
    pub fn new(entry: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);

        // Editor sering menulis file dalam beberapa langkah; tunggu sebentar lalu baca sekali.
        let (changes, incoming) = async_channel::unbounded::<()>();
        let reload = cx.spawn(async move |this, cx| {
            while incoming.recv().await.is_ok() {
                cx.background_executor().timer(Duration::from_millis(60)).await;
                while incoming.try_recv().is_ok() {}
                if this.update(cx, |view, cx| view.reload(cx)).is_err() {
                    break;
                }
            }
        });

        // Menutup jendela dengan perubahan yang belum disimpan: tanya dulu.
        let this = cx.entity().downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            let Some(view) = this.upgrade() else { return true };
            if !view.read(cx).is_dirty(cx) {
                return true;
            }
            view.update(cx, |view, cx| {
                view.guard(window, cx, |_, window, _| window.remove_window());
            });
            false
        });

        let input = cx.new(|cx| EditableTextState::new(StringStorage::default(), cx));

        let mut view = MapView {
            focus,
            entry: None,
            read_error: None,
            model: None,
            problems: Vec::new(),
            stale: false,
            buffers: Vec::new(),
            active: 0,
            code_open: true,
            alert: None,
            edited_shown: false,
            file_menu: false,
            pending_tab: None,
            tab_scroll: ScrollHandle::new(),
            scrolled_tab: None,
            valid: HashMap::new(),
            undo: Vec::new(),
            redo: Vec::new(),
            notice: None,
            popover: None,
            input,
            connect: None,
            moving: None,
            pointer: Point::default(),
            expanded: HashSet::new(),
            flow: None,
            pinned: None,
            hover_route: None,
            hover_box: None,
            scene: None,
            level: None,
            camera: Camera::default(),
            fit_pending: false,
            drag: None,
            titled: None,
            appearance: None,
            watched: BTreeSet::new(),
            watcher: None,
            changes,
            _reload: reload,
        };
        if let Some(entry) = entry {
            view.open(entry, cx);
        }
        view
    }

    pub fn open(&mut self, entry: PathBuf, cx: &mut Context<Self>) {
        self.entry = Some(entry.canonicalize().unwrap_or(entry));
        self.model = None;
        self.scene = None;
        self.flow = None;
        self.buffers.clear();
        self.active = 0;
        self.alert = None;
        self.popover = None;
        self.connect = None;
        self.moving = None;
        self.file_menu = false;
        self.valid.clear();
        self.undo.clear();
        self.redo.clear();
        self.notice = None;
        self.reload(cx);
    }

    fn root(&self) -> PathBuf {
        self.entry
            .as_deref()
            .and_then(Path::parent)
            .map(Path::to_path_buf)
            .unwrap_or_default()
    }

    /// Ada teks di editor yang belum disimpan ke disk.
    pub fn is_dirty(&self, cx: &App) -> bool {
        self.buffers.iter().any(|b| b.text.read(cx).as_str() != b.saved)
    }

    /// Isi file `name` di editor, kalau file itu bagian dari proyek.
    pub fn text(&self, name: &str, cx: &App) -> Option<String> {
        let buffer = self.buffers.iter().find(|b| b.name == name)?;
        Some(buffer.text.read(cx).as_str().to_string())
    }

    /// Ganti seluruh isi file `name` di editor, seperti kalau diketik. Belum disimpan ke disk.
    pub fn set_text(&mut self, name: &str, text: &str, cx: &mut Context<Self>) {
        if let Some(buffer) = self.buffers.iter().find(|b| b.name == name) {
            buffer.text.update(cx, |state, cx| state.emplace(text, cx));
        }
    }

    /// Disk berubah (atau file baru dibuka): samakan editor dengan disk, lalu kompilasi ulang.
    /// File yang sedang punya perubahan belum disimpan tidak ditimpa; pengguna ditanya mau pakai yang mana.
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        let root = self.root();
        for buffer in &mut self.buffers {
            let Ok(disk) = std::fs::read_to_string(root.join(&buffer.name)) else {
                continue;
            };
            let text = buffer.text.read(cx).as_str().to_string();
            if disk == buffer.saved {
                continue;
            }
            if text == buffer.saved {
                buffer.text.update(cx, |state, cx| state.emplace(&disk, cx));
                buffer.saved = disk;
            } else if text == disk {
                buffer.saved = disk;
                buffer.conflict = None;
            } else {
                buffer.conflict = Some(disk);
            }
        }
        self.recompile(cx);
    }

    /// File `name` berubah di disk saat masih punya ketikan belum disimpan.
    pub fn has_conflict(&self, name: &str) -> bool {
        self.buffers.iter().any(|b| b.name == name && b.conflict.is_some())
    }

    /// Selesaikan konflik file `name`: pakai isi disk (ketikan dibuang), atau pertahankan ketikan
    /// (isi disk ditimpa saat disimpan).
    pub fn resolve_conflict(&mut self, name: &str, use_disk: bool, cx: &mut Context<Self>) {
        let Some(buffer) = self.buffers.iter_mut().find(|b| b.name == name) else {
            return;
        };
        let Some(disk) = buffer.conflict.take() else { return };
        if use_disk {
            buffer.text.update(cx, |state, cx| state.emplace(&disk, cx));
        }
        buffer.saved = disk;
        self.alert = None;
        cx.notify();
    }

    /// Tulis semua file yang berubah ke disk. File yang sedang konflik dengan disk dilewati.
    pub fn save(&mut self, cx: &mut Context<Self>) {
        let root = self.root();
        self.alert = None;
        for buffer in &mut self.buffers {
            let text = buffer.text.read(cx).as_str().to_string();
            if text == buffer.saved {
                continue;
            }
            if buffer.conflict.is_some() {
                self.alert = Some(format!(
                    "{} belum disimpan: file itu berubah di disk. Pilih dulu versi yang dipakai.",
                    buffer.name
                ));
                continue;
            }
            match std::fs::write(root.join(&buffer.name), &text) {
                Ok(()) => buffer.saved = text,
                Err(e) => self.alert = Some(format!("Tidak bisa menyimpan {}: {e}", buffer.name)),
            }
        }
        cx.notify();
    }

    /// Jalankan `then`. Kalau ada perubahan yang belum disimpan, tanya dulu: simpan, buang, atau batal.
    fn guard(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) {
        if !self.is_dirty(cx) {
            then(self, window, cx);
            return;
        }
        let answer = window.prompt(
            PromptLevel::Warning,
            "Simpan perubahan sebelum lanjut?",
            Some("Ada perubahan di editor yang belum disimpan ke file. Kalau tidak disimpan, perubahan itu hilang."),
            &["Simpan", "Jangan simpan", "Batal"],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            let Ok(answer) = answer.await else { return };
            this.update_in(cx, |view, window, cx| {
                if answer == 0 {
                    view.save(cx);
                    if view.alert.is_some() {
                        return;
                    }
                }
                if answer <= 1 {
                    then(view, window, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// Samakan daftar buffer dengan file yang ikut dibaca compiler.
    fn adopt(&mut self, files: Vec<(String, String)>, cx: &mut Context<Self>) {
        let shown = self.buffers.get(self.active).map(|b| b.name.clone());
        let mut old: HashMap<String, Buffer> = self.buffers.drain(..).map(|b| (b.name.clone(), b)).collect();
        for (name, text) in files {
            let buffer = old.remove(&name).unwrap_or_else(|| {
                let state = cx.new(|cx| EditableTextState::new(StringStorage::from(text.as_str()), cx));
                let changed = cx.subscribe(&state, |view, _, _: &TextChanged, cx| {
                    if view.notice.as_ref().is_some_and(|(_, at, _)| *at != view.versions(cx)) {
                        view.notice = None;
                    }
                    view.recompile(cx);
                });
                Buffer {
                    name,
                    text: state,
                    saved: text,
                    conflict: None,
                    _changed: changed,
                }
            });
            self.buffers.push(buffer);
        }
        // File yang tidak lagi di-import tetap terbuka selama masih punya perubahan belum disimpan.
        let mut rest: Vec<Buffer> = old
            .into_values()
            .filter(|b| b.text.read(cx).as_str() != b.saved)
            .collect();
        rest.sort_by(|a, b| a.name.cmp(&b.name));
        self.buffers.extend(rest);
        let wanted = self
            .pending_tab
            .as_ref()
            .filter(|name| self.buffers.iter().any(|b| &b.name == *name));
        let shown = wanted.cloned().or(shown);
        if self.pending_tab.as_ref() == shown.as_ref() {
            self.pending_tab = None;
        }
        self.active = shown
            .and_then(|name| self.buffers.iter().position(|b| b.name == name))
            .unwrap_or(0);
    }

    /// Kompilasi teks yang ada di editor. Kalau hasilnya error, peta valid terakhir dipertahankan.
    fn recompile(&mut self, cx: &mut Context<Self>) {
        let Some(entry) = self.entry.clone() else { return };
        let edited: HashMap<String, String> = self
            .buffers
            .iter()
            .map(|b| (b.name.clone(), b.text.read(cx).as_str().to_string()))
            .collect();
        match project::compile(&entry, &edited) {
            Err(message) => {
                self.read_error = Some(message);
                self.problems.clear();
                self.stale = self.model.is_some();
                self.watch(entry.parent().map(PathBuf::from).into_iter().collect());
            }
            Ok(compiled) => {
                self.read_error = None;
                self.problems = compiled.problems;
                self.watch(compiled.folders);
                if compiled.model.is_some() {
                    self.valid = compiled.files.iter().cloned().collect();
                }
                self.adopt(compiled.files, cx);
                match compiled.model {
                    None => self.stale = self.model.is_some(),
                    Some(model) => {
                        let first = self.model.is_none();
                        let tree = Tree::new(&model);
                        if first {
                            self.expanded = tree.expanded_for_level(FIRST_LEVEL);
                            self.fit_pending = true;
                        } else {
                            // Yang masih ada tetap terbuka, supaya pandangan tidak berubah saat mengetik.
                            self.expanded.retain(|id| tree.has_children(id));
                            self.flow.take_if(|id| tree.flow(id).is_none());
                        }
                        self.pinned = None;
                        self.hover_route = None;
                        self.model = Some(model);
                        self.stale = false;
                        self.rebuild();
                    }
                }
            }
        }
        cx.notify();
    }

    fn watch(&mut self, folders: BTreeSet<PathBuf>) {
        if folders == self.watched && self.watcher.is_some() {
            return;
        }
        let changes = self.changes.clone();
        self.watcher = project::watch(&folders, move || {
            changes.try_send(()).ok();
        })
        .ok();
        self.watched = folders;
    }

    /// Paksa tema terang atau gelap. `None`: ikut pengaturan sistem.
    pub fn set_appearance(&mut self, appearance: Option<WindowAppearance>, cx: &mut Context<Self>) {
        self.appearance = appearance;
        cx.notify();
    }

    pub fn camera(&self) -> Camera {
        self.camera
    }

    /// Peta yang sedang digambar, kalau ada.
    pub fn scene(&self) -> Option<&Scene> {
        self.scene.as_deref()
    }

    /// Level Z1–Z4 yang cocok dengan elemen yang sedang terbuka.
    pub fn level(&self) -> Option<u8> {
        self.level
    }

    /// Peta berasal dari versi sebelum error yang sekarang.
    pub fn is_stale(&self) -> bool {
        self.stale
    }

    fn rebuild(&mut self) {
        let Some(model) = &self.model else {
            self.scene = None;
            return;
        };
        let tree = Tree::new(model);
        self.level = tree.level_of(&self.expanded);
        self.scene = Some(Rc::new(scene(&tree, &self.expanded, self.flow.as_deref())));
        self.hover_box = None;
    }

    pub fn set_level(&mut self, level: u8, cx: &mut Context<Self>) {
        let Some(model) = &self.model else { return };
        self.expanded = Tree::new(model).expanded_for_level(level);
        self.pinned = None;
        self.fit_pending = true;
        self.rebuild();
        cx.notify();
    }

    fn toggle(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.expanded.contains(id) {
            // Menutup wilayah juga menutup semua isinya.
            let inside = format!("{id}.");
            self.expanded.retain(|x| x != id && !x.starts_with(&inside));
        } else {
            self.expanded.insert(id.to_string());
        }
        self.pinned = None;
        self.rebuild();
        cx.notify();
    }

    /// Sorot satu alur, atau lepas sorotannya kalau sudah dipilih.
    pub fn toggle_flow(&mut self, id: &str, cx: &mut Context<Self>) {
        self.flow = if self.flow.as_deref() == Some(id) {
            None
        } else {
            Some(id.to_string())
        };
        self.pinned = None;
        self.rebuild();
        cx.notify();
    }

    fn toggle_pin(&mut self, route: usize, cx: &mut Context<Self>) {
        self.pinned = if self.pinned == Some(route) { None } else { Some(route) };
        if self.pinned.is_some() && self.flow.is_some() {
            // Menyematkan satu panah melepas sorotan flow.
            self.flow = None;
            self.rebuild();
        }
        cx.notify();
    }

    /// Kotak di bawah pointer yang bereaksi terhadap klik: tempat yang bisa dibuka, atau kepala wilayah/kartu.
    fn toggle_target(&self, at: Point<Pixels>) -> Option<&str> {
        let scene = self.scene.as_ref()?;
        let (x, y) = self.camera.to_map((f32::from(at.x), f32::from(at.y)));
        let hit = scene.boxes.iter().rev().find(|b| {
            let r = &b.rect;
            x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h
        })?;
        let head = match hit.kind {
            BoxKind::Place { opens: true } => hit.rect.h,
            BoxKind::Region => HEADER,
            BoxKind::Card => CARD_HEAD,
            BoxKind::Place { opens: false } | BoxKind::Member => return None,
        };
        (y <= hit.rect.y + head).then_some(hit.rect.id.as_str())
    }

    fn insets(&self) -> Insets {
        Insets {
            top: 76.0,
            right: if self.scene.is_some() {
                SIDE_WIDTH + MARGIN * 2.0
            } else {
                MARGIN
            },
            // Ruang untuk kapsul ukuran di bawah.
            bottom: MARGIN + TOOLBAR_HEIGHT + 8.0,
            left: if self.code_shown() {
                MARGIN + CODE_WIDTH + MARGIN
            } else {
                MARGIN + 8.0
            },
        }
    }

    fn zoom_by(&mut self, factor: f32, window: &Window, cx: &mut Context<Self>) {
        let view = window.viewport_size();
        self.camera
            .zoom_at(factor, (f32::from(view.width) / 2.0, f32::from(view.height) / 2.0));
        cx.notify();
    }

    fn pan_by(&mut self, dx: f32, dy: f32, cx: &mut Context<Self>) {
        self.camera.pan(dx, dy);
        cx.notify();
    }

    /// Nama `path` relatif terhadap folder file utama. File proyek harus `.dim` dan berada di dalam folder itu.
    fn project_name(&self, path: &Path) -> Result<String, String> {
        let root = self.root();
        let folder = path
            .parent()
            .and_then(|p| p.canonicalize().ok())
            .ok_or("Folder tujuan tidak ada.")?;
        let full = folder.join(path.file_name().ok_or("Nama file kosong.")?);
        let name = full
            .strip_prefix(&root)
            .ok()
            .and_then(Path::to_str)
            .ok_or_else(|| format!("File proyek harus berada di dalam {}.", root.display()))?
            .replace('\\', "/");
        if !name.ends_with(".dim") {
            return Err("Nama file harus berakhiran .dim.".into());
        }
        Ok(name)
    }

    /// Tulis `text` ke buffer `index` dan ke disk sekaligus.
    fn put(&mut self, index: usize, text: String, cx: &mut Context<Self>) -> Result<(), String> {
        let buffer = &mut self.buffers[index];
        let path = self
            .entry
            .as_deref()
            .and_then(Path::parent)
            .unwrap_or(Path::new(""))
            .join(&buffer.name);
        std::fs::write(path, &text).map_err(|e| format!("Tidak bisa menyimpan {}: {e}", buffer.name))?;
        buffer.text.update(cx, |state, cx| state.emplace(&text, cx));
        buffer.saved = text;
        Ok(())
    }

    /// Simpan semuanya dulu; gagal kalau ada yang tidak tersimpan.
    fn save_all(&mut self, cx: &mut Context<Self>) -> Result<(), String> {
        self.save(cx);
        match self.alert.take() {
            Some(message) => Err(message),
            None => Ok(()),
        }
    }

    /// Tambah file `path` ke proyek: dibuat kosong kalau belum ada, lalu di-import dari file utama
    /// (import-nya belum disimpan, seperti ketikan). Mengembalikan nama file di proyek.
    pub fn create_file(&mut self, path: &Path, cx: &mut Context<Self>) -> Result<String, String> {
        let name = self.project_name(path)?;
        let full = self.root().join(&name);
        if !full.exists() {
            std::fs::write(&full, "").map_err(|e| format!("Tidak bisa membuat {name}: {e}"))?;
        }
        let main = self.buffers.first().ok_or("Belum ada file utama.")?;
        let text = main.text.read(cx).as_str().to_string();
        match edit::add_import(&main.name, &text, &name) {
            Some(text) => {
                self.pending_tab = Some(name.clone());
                main.text.clone().update(cx, |state, cx| state.emplace(&text, cx));
            }
            None => self.active = self.buffers.iter().position(|b| b.name == name).unwrap_or(self.active),
        }
        cx.notify();
        Ok(name)
    }

    /// Ganti nama (atau pindahkan) file `name` ke `to`. Semua perubahan disimpan dulu, lalu import yang
    /// menunjuk ke file itu ikut diarahkan ke nama barunya.
    pub fn rename_file(&mut self, name: &str, to: &Path, cx: &mut Context<Self>) -> Result<String, String> {
        let new = self.project_name(to)?;
        if new == name {
            return Ok(new);
        }
        let root = self.root();
        let is_entry = self.buffers.first().is_some_and(|b| b.name == name);
        if is_entry && new.contains('/') {
            return Err("File utama hanya bisa diganti nama di folder yang sama.".into());
        }
        if root.join(&new).exists() {
            return Err(format!("{new} sudah ada."));
        }
        let mut names: Vec<String> = self.buffers.iter().map(|b| b.name.clone()).collect();
        names.push(new.clone());
        let before = self.file_snapshot(&names, cx);
        self.save_all(cx)?;
        if let Some(folder) = root.join(&new).parent() {
            std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        }
        std::fs::rename(root.join(name), root.join(&new))
            .map_err(|e| format!("Tidak bisa mengganti nama {name}: {e}"))?;
        // Import di dalam file yang pindah folder dihitung ulang dari tempat barunya.
        if let Some(text) = self.text(name, cx)
            && let Some(text) = edit::rebase_imports(name, &new, &text)
        {
            std::fs::write(root.join(&new), text).map_err(|e| e.to_string())?;
        }
        for index in 0..self.buffers.len() {
            let buffer = &self.buffers[index];
            if buffer.name == name {
                continue;
            }
            let text = buffer.text.read(cx).as_str().to_string();
            if let Some(text) = edit::retarget_imports(&buffer.name, &text, name, &new) {
                self.put(index, text, cx)?;
            }
        }
        self.buffers.retain(|b| b.name != name);
        if is_entry {
            self.entry = Some(root.join(&new));
            self.buffers.clear();
        }
        self.pending_tab = Some(new.clone());
        self.reload(cx);
        let after = self.file_snapshot(&names, cx);
        self.record(
            Change {
                label: format!("{name} diganti nama jadi {new}."),
                before,
                after,
                trashed: None,
            },
            cx,
        );
        Ok(new)
    }

    /// Hapus file `name` dari proyek: file-nya ke Tong Sampah (atau dihapus permanen kalau `to_trash`
    /// false), dan import yang menunjuk ke sana dibuang. Semua perubahan disimpan dulu. Bisa diurungkan.
    pub fn delete_file(&mut self, name: &str, to_trash: bool, cx: &mut Context<Self>) -> Result<(), String> {
        if self.buffers.first().is_some_and(|b| b.name == name) {
            return Err("File utama tidak bisa dihapus dari sini.".into());
        }
        if !self.buffers.iter().any(|b| b.name == name) {
            return Err(format!("{name} bukan bagian dari proyek."));
        }
        let names: Vec<String> = self.buffers.iter().map(|b| b.name.clone()).collect();
        let before = self.file_snapshot(&names, cx);
        self.save_all(cx)?;
        let path = self.root().join(name);
        let trashed = if to_trash {
            Some((name.to_string(), project::trash(&path)?))
        } else {
            std::fs::remove_file(&path).map_err(|e| format!("Tidak bisa menghapus {name}: {e}"))?;
            None
        };
        for index in 0..self.buffers.len() {
            let buffer = &self.buffers[index];
            if buffer.name == name {
                continue;
            }
            let text = buffer.text.read(cx).as_str().to_string();
            if let Some(text) = edit::drop_imports(&buffer.name, &text, name) {
                self.put(index, text, cx)?;
            }
        }
        self.buffers.retain(|b| b.name != name);
        self.active = 0;
        self.reload(cx);
        let after = self.file_snapshot(&names, cx);
        let label = match to_trash {
            true => format!("{name} dipindahkan ke Tong Sampah."),
            false => format!("{name} dihapus."),
        };
        self.record(
            Change {
                label,
                before,
                after,
                trashed,
            },
            cx,
        );
        Ok(())
    }

    /// Isi disk `names` dan ketikan yang belum disimpan, sebelum atau sesudah aksi file.
    fn file_snapshot(&self, names: &[String], cx: &App) -> Snapshot {
        let root = self.root();
        Snapshot {
            disk: names
                .iter()
                .map(|name| (name.clone(), std::fs::read_to_string(root.join(name)).ok()))
                .collect(),
            typed: self
                .buffers
                .iter()
                .filter(|b| b.text.read(cx).as_str() != b.saved)
                .map(|b| (b.name.clone(), b.text.read(cx).as_str().to_string()))
                .collect(),
            entry: self.entry.clone(),
        }
    }

    /// Versi teks semua buffer, untuk tahu apakah pengguna sudah mengetik sejak sebuah kabar.
    fn versions(&self, cx: &App) -> Vec<u16> {
        self.buffers.iter().map(|b| b.text.read(cx).version()).collect()
    }

    fn record(&mut self, change: Change, cx: &mut Context<Self>) {
        self.notice = Some((change.label.clone(), self.versions(cx), false));
        self.undo.push(change);
        self.redo.clear();
        cx.notify();
    }

    /// Kabar tentang perubahan terakhir (mis. "Web dihapus."), kalau masih berlaku.
    pub fn notice(&self) -> Option<&str> {
        self.notice.as_ref().map(|(text, _, _)| text.as_str())
    }

    /// Urungkan perubahan terakhir dari peta atau dari aksi file.
    pub fn undo(&mut self, cx: &mut Context<Self>) {
        self.step(true, cx);
    }

    /// Ulangi perubahan yang terakhir diurungkan.
    pub fn redo(&mut self, cx: &mut Context<Self>) {
        self.step(false, cx);
    }

    fn step(&mut self, back: bool, cx: &mut Context<Self>) {
        let stack = if back { &mut self.undo } else { &mut self.redo };
        let Some(mut change) = stack.pop() else { return };
        self.popover = None;
        match self.restore(&mut change, back, cx) {
            Ok(()) => {
                let word = if back { "Diurungkan" } else { "Diulangi" };
                self.notice = Some((format!("{word}: {}", change.label), self.versions(cx), back));
                self.alert = None;
                if back {
                    self.redo.push(change);
                } else {
                    self.undo.push(change);
                }
            }
            Err(message) => {
                self.notice = None;
                self.alert = Some(message);
            }
        }
        cx.notify();
    }

    /// Kembalikan keadaan sebelum (`back`) atau sesudah perubahan. Tidak ada yang ditimpa kalau teks atau
    /// disk sudah berubah lagi sejak perubahan itu.
    fn restore(&mut self, change: &mut Change, back: bool, cx: &mut Context<Self>) -> Result<(), String> {
        let (to, from) = match back {
            true => (change.before.clone(), change.after.clone()),
            false => (change.after.clone(), change.before.clone()),
        };
        if to.disk.is_empty() {
            for (name, text) in &from.typed {
                if self.text(name, cx).as_ref() != Some(text) {
                    return Err(format!(
                        "{name} sudah diketik ulang sejak perubahan itu, jadi tidak dikembalikan. Pakai ⌘Z di editor kode."
                    ));
                }
            }
            for (name, text) in &to.typed {
                self.set_text(name, text, cx);
            }
            return Ok(());
        }
        // Ketikan yang belum disimpan harus persis yang tercatat, supaya tidak ada ketikan baru yang hilang.
        let typed: Vec<(String, String)> = self
            .buffers
            .iter()
            .filter(|b| b.text.read(cx).as_str() != b.saved)
            .map(|b| (b.name.clone(), b.text.read(cx).as_str().to_string()))
            .collect();
        if typed.len() != from.typed.len() || typed.iter().any(|t| !from.typed.contains(t)) {
            return Err("Simpan atau buang dulu ketikan yang belum disimpan, baru urungkan perubahan file.".into());
        }
        let root = self.root();
        for (name, content) in &from.disk {
            if std::fs::read_to_string(root.join(name)).ok() != *content {
                return Err(format!(
                    "{name} sudah berubah di disk sejak perubahan itu, jadi tidak dikembalikan."
                ));
            }
        }
        if back && let Some((name, at)) = &change.trashed {
            // Ambil kembali dari Tong Sampah. Kalau tidak bisa, isinya ditulis ulang di bawah.
            std::fs::rename(at, root.join(name)).ok();
        }
        for (name, content) in &to.disk {
            let path = root.join(name);
            match content {
                Some(content) => {
                    if std::fs::read_to_string(&path).ok().as_ref() != Some(content) {
                        if let Some(folder) = path.parent() {
                            std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
                        }
                        std::fs::write(&path, content).map_err(|e| format!("Tidak bisa menulis {name}: {e}"))?;
                    }
                }
                None if path.exists() => match &mut change.trashed {
                    Some((trashed, at)) if !back && trashed == name => *at = project::trash(&path)?,
                    _ => std::fs::remove_file(&path).map_err(|e| format!("Tidak bisa menghapus {name}: {e}"))?,
                },
                None => {}
            }
        }
        self.pending_tab = self.buffers.get(self.active).map(|b| b.name.clone());
        self.entry = to.entry.clone();
        self.buffers.clear();
        self.reload(cx);
        for (name, text) in &to.typed {
            self.set_text(name, text, cx);
        }
        Ok(())
    }

    /// Jalankan aksi yang bisa gagal; pesan gagalnya tampil di daftar masalah.
    fn attempt<T>(&mut self, result: Result<T, String>, cx: &mut Context<Self>) {
        self.alert = result.err();
        if self.alert.is_some() {
            self.notice = None;
        }
        cx.notify();
    }

    fn add_file_dialog(&mut self, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_new_path(&self.root(), Some("baru.dim"));
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(path))) = picked.await else { return };
            this.update(cx, |view, cx| {
                let result = view.create_file(&path, cx);
                view.attempt(result, cx);
            })
            .ok();
        })
        .detach();
    }

    fn rename_dialog(&mut self, cx: &mut Context<Self>) {
        let Some(name) = self.buffers.get(self.active).map(|b| b.name.clone()) else {
            return;
        };
        let full = self.root().join(&name);
        let folder = full.parent().map(Path::to_path_buf).unwrap_or_default();
        let file = full.file_name().and_then(|n| n.to_str()).unwrap_or(&name).to_string();
        let picked = cx.prompt_for_new_path(&folder, Some(&file));
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(path))) = picked.await else { return };
            this.update(cx, |view, cx| {
                let result = view.rename_file(&name, &path, cx);
                view.attempt(result, cx);
            })
            .ok();
        })
        .detach();
    }

    fn delete_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(name) = self.buffers.get(self.active).map(|b| b.name.clone()) else {
            return;
        };
        let answer = window.prompt(
            PromptLevel::Warning,
            &format!("Pindahkan {name} ke Tong Sampah?"),
            Some("Semua perubahan disimpan dulu, dan import ke file ini di file lain ikut dibuang. Bisa diurungkan dengan ⌘Z di peta."),
            &["Pindahkan ke Tong Sampah", "Batal"],
            cx,
        );
        cx.spawn(async move |this, cx| {
            if answer.await != Ok(0) {
                return;
            }
            this.update(cx, |view, cx| {
                let result = view.delete_file(&name, true, cx);
                view.file_menu = false;
                view.attempt(result, cx);
            })
            .ok();
        })
        .detach();
    }

    /// Model yang dipakai untuk mengedit lewat peta. Selama teks sedang error, ini model valid terakhir:
    /// edit dihitung dari teks versi itu lalu dipindah ke teks yang sedang diketik (lihat `commit`).
    fn editable_model(&self) -> Result<&Model, String> {
        self.model.as_ref().ok_or_else(|| "Belum ada peta untuk diedit.".into())
    }

    fn valid_text(&self, file: &str) -> Result<&str, String> {
        self.valid
            .get(file)
            .map(String::as_str)
            .ok_or_else(|| format!("{file} tidak ada di versi valid terakhir."))
    }

    /// Rentang byte `span` di teks versi valid terakhir.
    fn span_range(&self, span: &SpanOut) -> Result<Range<usize>, String> {
        let text = self.valid_text(&span.file)?;
        Ok(edit::offset_at(text, span.line, span.col)..edit::offset_at(text, span.end_line, span.end_col))
    }

    fn main_name(&self) -> Result<String, String> {
        self.buffers
            .first()
            .map(|b| b.name.clone())
            .ok_or_else(|| "Belum ada file utama.".into())
    }

    /// Kompilasi versi valid terakhir dengan `planned` (isi baru beberapa file), lalu periksa hasilnya.
    fn verify(
        &self,
        what: &str,
        planned: &[(String, String)],
        check: &dyn Fn(&Model) -> Result<(), String>,
    ) -> Result<(), String> {
        let entry = self.entry.as_ref().ok_or("Belum ada file.")?;
        let mut texts = self.valid.clone();
        texts.extend(planned.iter().cloned());
        let compiled = project::compile(entry, &texts)?;
        if let Some(p) = compiled.problems.iter().find(|p| p.error) {
            return Err(format!("{what} tidak jadi: hasilnya error di {}: {}", p.at, p.message));
        }
        let model = compiled
            .model
            .ok_or_else(|| format!("{what} tidak jadi: hasilnya tidak bisa dibaca."))?;
        check(&model).map_err(|why| format!("{what} tidak jadi: {why}"))
    }

    /// Tulis perubahan dari peta ke editor, seperti ketikan (belum disimpan). `planned`: isi baru file yang
    /// berubah, dihitung dari versi valid terakhir. Hasilnya diperiksa compiler dulu. Kalau teks di editor
    /// sudah berbeda (sedang error), perubahannya dipindah ke sana selama bagian yang diubah tidak sedang
    /// diedit.
    fn commit(
        &mut self,
        label: String,
        what: &str,
        planned: Vec<(String, String)>,
        check: &dyn Fn(&Model) -> Result<(), String>,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        self.verify(what, &planned, check)?;
        let mut before = Vec::new();
        let mut after = Vec::new();
        for (name, text) in planned {
            let valid = self.valid_text(&name)?;
            let current = self.text(&name, cx).ok_or_else(|| format!("{name} tidak terbuka."))?;
            let result = if current == valid {
                text
            } else {
                let (range, with) = edit::difference(valid, &text);
                let range = edit::carry(valid, &current, range).ok_or_else(|| {
                    format!(
                        "{what} tidak jadi: bagian {name} yang perlu diubah sedang diedit dan masih error. Perbaiki error-nya dulu."
                    )
                })?;
                let mut result = current.clone();
                result.replace_range(range, &with);
                result
            };
            before.push((name.clone(), current));
            after.push((name, result));
        }
        for (name, text) in &after {
            self.set_text(name, text, cx);
        }
        self.record(
            Change {
                label,
                before: Snapshot::text(before),
                after: Snapshot::text(after),
                trashed: None,
            },
            cx,
        );
        Ok(())
    }

    /// Tambah elemen berjenis `kind` bernama `name` di dalam `parent` (atau di tingkat teratas), dengan
    /// menulisnya ke teks sumber. Belum disimpan ke disk. Mengembalikan id elemen baru.
    pub fn add_element(
        &mut self,
        parent: Option<&str>,
        kind: &str,
        name: &str,
        cx: &mut Context<Self>,
    ) -> Result<String, String> {
        let model = self.editable_model()?.clone();
        let tree = Tree::new(&model);
        let node = match parent {
            Some(id) => Some(tree.node(id).ok_or_else(|| format!("{id} tidak ada di peta."))?),
            None => None,
        };
        if !child_kinds(node.map(|n| n.kind)).contains(&kind) {
            return Err(format!("{kind} tidak bisa ditaruh di sini."));
        }
        let taken: Vec<&str> = tree
            .children(parent)
            .iter()
            .map(|id| id.rsplit(['.', ':']).next().unwrap_or(id))
            .collect();
        let id = edit::unique_id(&edit::id_from_name(name), &taken);
        let (file, text, full) = match node {
            None => {
                let main = self.main_name()?;
                let text = edit::add_top_level(self.valid_text(&main)?, kind, &id, name);
                (main, text, id)
            }
            Some(node) => {
                let span = self.span_range(&node.span)?;
                let text = edit::add_child(self.valid_text(&node.span.file)?, span, kind, &id, name)
                    .ok_or("Posisi elemen tidak ditemukan di teks.")?;
                (node.span.file.clone(), text, format!("{}.{id}", node.id))
            }
        };
        let wanted = full.clone();
        self.commit(
            format!("{} ditambahkan.", name.trim()),
            "Menambah elemen",
            vec![(file, text)],
            &|m| match m.nodes.iter().any(|n| n.id == wanted) {
                true => Ok(()),
                false => Err(format!("{wanted} tidak muncul di model.")),
            },
            cx,
        )?;
        if let Some(parent) = parent {
            // Induknya dibuka supaya elemen baru langsung terlihat.
            self.expanded.insert(parent.to_string());
            self.rebuild();
        }
        Ok(full)
    }

    /// Tambah relasi `from -> to` di akhir file utama. `label` boleh kosong. Belum disimpan ke disk.
    pub fn add_relation(&mut self, from: &str, to: &str, label: &str, cx: &mut Context<Self>) -> Result<(), String> {
        let count = self.editable_model()?.edges.len();
        let main = self.main_name()?;
        let text = edit::add_relation(self.valid_text(&main)?, from, to, label);
        let label = format!("Panah {} → {} ditambahkan.", self.node_name(from), self.node_name(to));
        self.commit(
            label,
            "Menambah panah",
            vec![(main, text)],
            &|m| match m.edges.len() == count + 1 {
                true => Ok(()),
                false => Err("panahnya tidak muncul di model.".into()),
            },
            cx,
        )
    }

    /// Ganti nama tampilan elemen `id`. Id-nya tetap, jadi semua rujukan ke elemen itu tetap tersambung.
    pub fn rename_element(&mut self, id: &str, name: &str, cx: &mut Context<Self>) -> Result<(), String> {
        let name = name.trim().to_string();
        if name.is_empty() {
            return Err("Nama tidak boleh kosong.".into());
        }
        let node = self
            .editable_model()?
            .nodes
            .iter()
            .find(|n| n.id == id)
            .ok_or_else(|| format!("{id} tidak ada di peta."))?
            .clone();
        let text = self.valid_text(&node.span.file)?;
        let (id_at, name_at) =
            edit::element_parts(text, self.span_range(&node.span)?).ok_or("Posisi elemen tidak ditemukan di teks.")?;
        let Some(change) = edit::set_string(text, name_at, id_at.end, &name) else {
            return Ok(());
        };
        let text = edit::apply(text, vec![change], &mut []);
        let wanted = (id.to_string(), name.clone());
        self.commit(
            format!("{} diganti nama jadi {name}.", node.name),
            "Mengganti nama",
            vec![(node.span.file.clone(), text)],
            &|m| match m.nodes.iter().any(|n| n.id == wanted.0 && n.name == wanted.1) {
                true => Ok(()),
                false => Err("nama barunya tidak terbaca di model.".into()),
            },
            cx,
        )
    }

    /// Yang ikut hilang kalau elemen `id` dihapus: jumlah isinya dan jumlah panah yang menyentuhnya.
    pub fn delete_reach(&self, id: &str) -> (usize, usize) {
        let Some(model) = &self.model else { return (0, 0) };
        let inside = model.nodes.iter().filter(|n| n.id != id && within(&n.id, id)).count();
        let edges = model
            .edges
            .iter()
            .filter(|e| within(&e.from, id) || within(&e.to, id))
            .count();
        (inside, edges)
    }

    /// Statement yang dibuang untuk menghapus relasi `edges`, termasuk `step` flow yang merujuknya,
    /// dikelompokkan per file. Relasi di dalam `skip` (file dan rentang) tidak dihitung.
    fn relation_cuts(
        &self,
        model: &Model,
        edges: &[&dim::model::Edge],
        cuts: &mut HashMap<String, Vec<Range<usize>>>,
    ) -> Result<(), String> {
        for e in edges {
            let range = self.span_range(&e.span)?;
            let text = self.valid_text(&e.span.file)?;
            cuts.entry(e.span.file.clone())
                .or_default()
                .push(edit::statement_extent(text, range));
        }
        // Flow hanya bisa merujuk relasi lewat id eksplisit; id bawaan berbentuk `a->b#0`.
        let named: Vec<&str> = edges
            .iter()
            .filter(|e| !e.id.contains("->"))
            .map(|e| e.id.as_str())
            .collect();
        if named.is_empty() {
            return Ok(());
        }
        for flow in &model.flows {
            let text = self.valid_text(&flow.span.file)?;
            let steps = edit::steps_to(text, self.span_range(&flow.span)?, &named);
            cuts.entry(flow.span.file.clone()).or_default().extend(steps);
        }
        Ok(())
    }

    /// Isi baru file yang kehilangan rentang di `cuts`.
    fn cut(&self, cuts: HashMap<String, Vec<Range<usize>>>) -> Result<Vec<(String, String)>, String> {
        let mut planned = Vec::new();
        for (name, ranges) in cuts {
            let text = self.valid_text(&name)?;
            let edits = edit::outermost(ranges)
                .into_iter()
                .map(|r| (r, String::new()))
                .collect();
            planned.push((name, edit::apply(text, edits, &mut [])));
        }
        Ok(planned)
    }

    /// Hapus elemen `id` beserta isinya, panah yang menyentuhnya, `step` flow yang memakai panah itu, dan
    /// `extend` yang mengisinya. Belum disimpan ke disk; bisa diurungkan.
    pub fn delete_element(&mut self, id: &str, cx: &mut Context<Self>) -> Result<(), String> {
        let model = self.editable_model()?.clone();
        let node = model
            .nodes
            .iter()
            .find(|n| n.id == id)
            .ok_or_else(|| format!("{id} tidak ada di peta."))?;
        let mut cuts: HashMap<String, Vec<Range<usize>>> = HashMap::new();
        let text = self.valid_text(&node.span.file)?;
        cuts.entry(node.span.file.clone())
            .or_default()
            .push(edit::statement_extent(text, self.span_range(&node.span)?));
        let touching: Vec<&dim::model::Edge> = model
            .edges
            .iter()
            .filter(|e| within(&e.from, id) || within(&e.to, id))
            .collect();
        self.relation_cuts(&model, &touching, &mut cuts)?;
        for (name, text) in &self.valid {
            for (range, path) in edit::extends(text) {
                if within(&path.text, id) {
                    cuts.entry(name.clone())
                        .or_default()
                        .push(edit::statement_extent(text, range));
                }
            }
        }
        let planned = self.cut(cuts)?;
        let gone = model.nodes.iter().filter(|n| within(&n.id, id)).count();
        let left = model.nodes.len() - gone;
        let root = id.to_string();
        self.commit(
            format!("{} dihapus.", node.name),
            &format!("Menghapus {}", node.name),
            planned,
            &|m| match m.nodes.len() == left && !m.nodes.iter().any(|n| within(&n.id, &root)) {
                true => Ok(()),
                false => Err("masih ada yang merujuk elemen itu dengan cara yang tidak bisa dibuang otomatis.".into()),
            },
            cx,
        )
    }

    /// Pindahkan elemen `id` ke dalam elemen `to`. Id lengkapnya berubah, jadi panah dan `extend` yang
    /// merujuknya ikut ditulis ulang. Mengembalikan id barunya.
    pub fn move_element(&mut self, id: &str, to: &str, cx: &mut Context<Self>) -> Result<String, String> {
        let model = self.editable_model()?.clone();
        let tree = Tree::new(&model);
        let node = tree.node(id).ok_or_else(|| format!("{id} tidak ada di peta."))?;
        let target = tree.node(to).ok_or_else(|| format!("{to} tidak ada di peta."))?;
        if within(to, id) {
            return Err(format!("{} tidak bisa dipindah ke dalam dirinya sendiri.", node.name));
        }
        if node.parent.as_deref() == Some(to) {
            return Err(format!("{} sudah berada di dalam {}.", node.name, target.name));
        }
        if !child_kinds(Some(target.kind)).contains(&node.kind) {
            return Err(format!(
                "{} tidak bisa berada di dalam {} ({} di dalam {}).",
                node.name, target.name, node.kind, target.kind
            ));
        }
        let local = id.rsplit('.').next().unwrap_or(id);
        if tree
            .children(Some(to))
            .iter()
            .any(|c| c.rsplit('.').next() == Some(local))
        {
            return Err(format!("{} sudah punya isi ber-id {local}.", target.name));
        }
        let new_id = format!("{to}.{local}");
        let remap = |x: &str| match within(x, id) {
            true => format!("{new_id}{}", &x[id.len()..]),
            false => x.to_string(),
        };
        let mut nodes: Vec<String> = model.nodes.iter().map(|n| remap(&n.id)).collect();
        let mut edges: Vec<(String, String, Option<String>)> = model
            .edges
            .iter()
            .map(|e| (remap(&e.from), remap(&e.to), e.label.clone()))
            .collect();
        nodes.sort();
        edges.sort();
        let check = move |m: &Model| {
            let mut got: Vec<String> = m.nodes.iter().map(|n| n.id.clone()).collect();
            let mut got_edges: Vec<(String, String, Option<String>)> = m
                .edges
                .iter()
                .map(|e| (e.from.clone(), e.to.clone(), e.label.clone()))
                .collect();
            got.sort();
            got_edges.sort();
            match got == nodes && got_edges == edges {
                true => Ok(()),
                false => Err("ada rujukan yang tidak bisa diperbarui otomatis.".into()),
            }
        };
        let what = format!("Memindah {}", node.name);
        // Coba dulu dengan path seperti biasa ditulis; kalau ada yang jadi merujuk elemen lain, pakai path absolut.
        let plain = self.plan_move(&model, id, &new_id, to, false)?;
        let planned = match self.verify(&what, &plain, &check) {
            Ok(()) => plain,
            Err(_) => self.plan_move(&model, id, &new_id, to, true)?,
        };
        self.commit(
            format!("{} dipindah ke {}.", node.name, target.name),
            &what,
            planned,
            &check,
            cx,
        )?;
        // Yang terbuka tetap terbuka di tempat barunya, dan tujuannya dibuka supaya hasilnya terlihat.
        self.expanded = self.expanded.iter().map(|x| remap(x)).collect();
        self.expanded.insert(to.to_string());
        self.rebuild();
        Ok(new_id)
    }

    /// Isi baru file untuk memindah `id` ke dalam `to` (jadi `new_id`). `absolute`: semua rujukan yang
    /// disentuh ditulis sebagai path absolut (`::a.b`), termasuk rujukan keluar dari elemen yang dipindah.
    fn plan_move(
        &self,
        model: &Model,
        id: &str,
        new_id: &str,
        to: &str,
        absolute: bool,
    ) -> Result<Vec<(String, String)>, String> {
        let remap = |x: &str| match within(x, id) {
            true => format!("{new_id}{}", &x[id.len()..]),
            false => x.to_string(),
        };
        let path = |x: &str| match absolute {
            true => format!("::{}", remap(x)),
            false => remap(x),
        };
        let node = model
            .nodes
            .iter()
            .find(|n| n.id == id)
            .ok_or("Elemen tidak ditemukan.")?;
        let target = model
            .nodes
            .iter()
            .find(|n| n.id == to)
            .ok_or("Tujuan tidak ditemukan.")?;
        let source = node.span.file.clone();
        let moved = edit::with_semicolon(self.valid_text(&source)?, self.span_range(&node.span)?);

        let mut edits: HashMap<String, Vec<(Range<usize>, String)>> = HashMap::new();
        for e in &model.edges {
            let range = self.span_range(&e.span)?;
            let inside = e.span.file == source && range.start >= moved.start && range.end <= moved.end;
            let touches = within(&e.from, id) || within(&e.to, id);
            // Path di dalam blok yang dipindah relatif terhadap blok itu, jadi tetap benar; kecuali yang
            // merujuk ke luar, yang baru ditulis ulang di percobaan absolut.
            if !(touches && !inside) && !(absolute && inside) {
                continue;
            }
            let parts = edit::relation_parts(self.valid_text(&e.span.file)?, range)
                .ok_or("Posisi panah tidak ditemukan di teks.")?;
            for (at, end) in [(parts.from, &e.from), (parts.to, &e.to)] {
                if within(end, id) || (absolute && inside) {
                    edits
                        .entry(e.span.file.clone())
                        .or_default()
                        .push((at.range, path(end)));
                }
            }
        }
        for (name, text) in &self.valid {
            for (_, at) in edit::extends(text) {
                if within(&at.text, id) {
                    edits.entry(name.clone()).or_default().push((at.range, path(&at.text)));
                }
            }
        }

        let mut target_at = self.span_range(&target.span)?;
        let destination = target.span.file.clone();
        let mut files: Vec<String> = edits.keys().cloned().collect();
        files.extend([source.clone(), destination.clone()]);
        files.sort();
        files.dedup();
        let mut texts: HashMap<String, String> = HashMap::new();
        let mut moved_at = moved.clone();
        for name in files {
            let mut tracked = vec![moved_at.clone(), target_at.clone()];
            let text = edit::apply(
                self.valid_text(&name)?,
                edits.remove(&name).unwrap_or_default(),
                &mut tracked,
            );
            if name == source {
                moved_at = tracked[0].clone();
            }
            if name == destination {
                target_at = tracked[1].clone();
            }
            texts.insert(name, text);
        }

        // Potong statement-nya dari tempat lama, lalu taruh di dalam tujuan.
        let text = &texts[&source];
        let statement = text[moved_at.clone()].to_string();
        let indent: String = text[..moved_at.start]
            .rsplit('\n')
            .next()
            .unwrap_or("")
            .chars()
            .take_while(|c| c.is_whitespace())
            .collect();
        let mut tracked = [target_at.clone()];
        let removal = edit::statement_extent(text, moved_at);
        let without = edit::apply(text, vec![(removal, String::new())], &mut tracked);
        texts.insert(source.clone(), without);
        if destination == source {
            target_at = tracked[0].clone();
        }
        let inserted = edit::insert_child(&texts[&destination], target_at, &statement, &indent)
            .ok_or("Posisi tujuan tidak ditemukan di teks.")?;
        texts.insert(destination, inserted);
        Ok(texts
            .into_iter()
            .filter(|(name, text)| self.valid.get(name) != Some(text))
            .collect())
    }

    /// Relasi asli yang tergabung di panah ke-`route` pada peta yang sedang tampil.
    pub fn route_relations(&self, route: usize) -> Vec<dim::model::Edge> {
        let Some(model) = &self.model else { return Vec::new() };
        let tree = Tree::new(model);
        let lifted = tree.lift_edges(&self.expanded);
        let Some(route) = lifted.get(route) else {
            return Vec::new();
        };
        route
            .sources
            .iter()
            .filter_map(|id| model.edges.iter().find(|e| &e.id == id).cloned())
            .collect()
    }

    /// Ganti label relasi `edge`. Label kosong membuang labelnya.
    pub fn relabel_relation(&mut self, edge: &str, label: &str, cx: &mut Context<Self>) -> Result<(), String> {
        let model = self.editable_model()?;
        let e = model
            .edges
            .iter()
            .find(|e| e.id == edge)
            .ok_or("Panah itu tidak ada lagi.")?
            .clone();
        let count = model.edges.len();
        let text = self.valid_text(&e.span.file)?;
        let parts =
            edit::relation_parts(text, self.span_range(&e.span)?).ok_or("Posisi panah tidak ditemukan di teks.")?;
        let Some(change) = edit::set_string(text, parts.label, parts.to.range.end, label) else {
            return Ok(());
        };
        let text = edit::apply(text, vec![change], &mut []);
        let name = format!("{} → {}", self.node_name(&e.from), self.node_name(&e.to));
        self.commit(
            format!("Label panah {name} diganti."),
            "Mengganti label",
            vec![(e.span.file.clone(), text)],
            &|m| match m.edges.len() == count {
                true => Ok(()),
                false => Err("jumlah panahnya berubah.".into()),
            },
            cx,
        )
    }

    /// Hapus relasi `edge`, beserta `step` flow yang memakainya. Belum disimpan ke disk; bisa diurungkan.
    pub fn delete_relation(&mut self, edge: &str, cx: &mut Context<Self>) -> Result<(), String> {
        let model = self.editable_model()?.clone();
        let e = model
            .edges
            .iter()
            .find(|e| e.id == edge)
            .ok_or("Panah itu tidak ada lagi.")?;
        let mut cuts = HashMap::new();
        self.relation_cuts(&model, &[e], &mut cuts)?;
        let planned = self.cut(cuts)?;
        let left = model.edges.len() - 1;
        let name = format!("{} → {}", self.node_name(&e.from), self.node_name(&e.to));
        self.commit(
            format!("Panah {name} dihapus."),
            "Menghapus panah",
            planned,
            &|m| match m.edges.len() == left {
                true => Ok(()),
                false => Err("jumlah panahnya tidak berkurang satu.".into()),
            },
            cx,
        )
    }

    /// Kotak elemen di bawah pointer. Baris kartu (field, method) dilewati: yang dipilih kartunya.
    fn box_at(&self, at: Point<Pixels>) -> Option<&str> {
        let scene = self.scene.as_ref()?;
        let (x, y) = self.camera.to_map((f32::from(at.x), f32::from(at.y)));
        scene
            .boxes
            .iter()
            .rev()
            .filter(|b| b.kind != BoxKind::Member)
            .find(|b| {
                let r = &b.rect;
                x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h
            })
            .map(|b| b.rect.id.as_str())
    }

    fn node_name(&self, id: &str) -> String {
        let node = self.model.as_ref().and_then(|m| m.nodes.iter().find(|n| n.id == id));
        node.map_or_else(|| id.to_string(), |n| n.name.clone())
    }

    /// Popover edit sedang terbuka.
    pub fn popover_open(&self) -> bool {
        self.popover.is_some()
    }

    fn open_popover(&mut self, what: Popover, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let initial = match &what {
            Popover::Rename { id } => self.node_name(id),
            Popover::Label { edge } => self
                .model
                .as_ref()
                .and_then(|m| m.edges.iter().find(|e| &e.id == edge))
                .and_then(|e| e.label.clone())
                .unwrap_or_default(),
            _ => String::new(),
        };
        self.input.update(cx, |state, cx| state.emplace(&initial, cx));
        let asks = match &what {
            Popover::Add { kinds, .. } => !kinds.is_empty(),
            Popover::Delete { .. } => false,
            _ => true,
        };
        self.popover = Some((what, at));
        self.connect = None;
        self.moving = None;
        let focus = if asks {
            self.input.read(cx).focus_handle(cx)
        } else {
            self.focus.clone()
        };
        window.focus(&focus, cx);
        cx.notify();
    }

    /// Klik kanan di peta: tambah elemen di dalam kotak yang diklik, atau di tingkat teratas.
    fn context_click(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let model = match self.editable_model() {
            Ok(model) => model,
            Err(message) => return self.attempt::<()>(Err(message), cx),
        };
        let parent = self.box_at(event.position).map(str::to_string);
        let kind = parent
            .as_deref()
            .and_then(|id| model.nodes.iter().find(|n| n.id == id))
            .map(|n| n.kind);
        let what = Popover::Add {
            kinds: child_kinds(kind),
            parent,
            kind: 0,
        };
        // Tanpa ini, klik yang sama mengembalikan fokus ke peta dan kolom nama tidak bisa langsung diketik.
        window.prevent_default();
        self.open_popover(what, event.position, window, cx);
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((what, at)) = self.popover.take() else { return };
        let text = self.input.read(cx).as_str().trim().to_string();
        let result = match &what {
            Popover::Add { parent, kinds, kind } => {
                let Some(kind) = kinds.get(*kind).copied() else { return };
                if text.is_empty() {
                    // Nama wajib diisi: popover tetap terbuka.
                    self.popover = Some((what, at));
                    return;
                }
                self.add_element(parent.as_deref(), kind, &text, cx).map(|_| ())
            }
            Popover::Rename { id } => {
                if text.is_empty() {
                    self.popover = Some((what, at));
                    return;
                }
                self.rename_element(id, &text, cx)
            }
            Popover::Delete { id } => self.delete_element(id, cx),
            Popover::Relation { from, to } => self.add_relation(from, to, &text, cx),
            Popover::Label { edge } => self.relabel_relation(edge, &text, cx),
        };
        window.focus(&self.focus, cx);
        self.attempt(result, cx);
    }

    /// Esc: tutup popover, batalkan panah yang sedang ditarik, dan kembalikan fokus ke peta.
    fn cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.popover = None;
        self.connect = None;
        self.moving = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn start_connect(&mut self, from: String, window: &mut Window, cx: &mut Context<Self>) {
        self.popover = None;
        self.moving = None;
        self.connect = Some(from);
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// Mulai memindah elemen `id`: klik berikutnya di peta memilih tujuannya.
    pub fn start_move(&mut self, id: &str, cx: &mut Context<Self>) {
        self.popover = None;
        self.connect = None;
        self.moving = Some(id.to_string());
        cx.notify();
    }

    /// Tab di editor kode: dua spasi, sama dengan indentasi contoh di docs.
    fn indent(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(buffer) = self.buffers.get(self.active) else {
            return;
        };
        if buffer.text.read(cx).focus_handle(cx).is_focused(window) {
            buffer
                .text
                .clone()
                .update(cx, |state, cx| state.replace_text_in_range(None, "  ", window, cx));
        }
    }

    fn code_shown(&self) -> bool {
        self.code_open && !self.buffers.is_empty()
    }

    pub fn toggle_code(&mut self, cx: &mut Context<Self>) {
        self.code_open = !self.code_open;
        self.fit_pending = true;
        cx.notify();
    }

    /// Tampilkan file `name` di editor kode dan taruh kursor di `offset`.
    fn jump(&mut self, name: &str, offset: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self.buffers.iter().position(|b| b.name == name) else {
            return;
        };
        self.active = index;
        if !self.code_open {
            self.toggle_code(cx);
        }
        let text = self.buffers[index].text.clone();
        text.update(cx, |state, cx| state.move_to(offset, cx));
        let focus = text.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
        cx.notify();
    }

    fn open_file(&mut self, _: &OpenFile, window: &mut Window, cx: &mut Context<Self>) {
        self.guard(window, cx, |_, _, cx| {
            let picked = cx.prompt_for_paths(PathPromptOptions {
                files: true,
                directories: false,
                multiple: false,
                prompt: Some("Buka".into()),
            });
            cx.spawn(async move |this, cx| {
                if let Ok(Ok(Some(paths))) = picked.await
                    && let Some(path) = paths.into_iter().next()
                {
                    this.update(cx, |view, cx| view.open(path, cx)).ok();
                }
            })
            .detach();
        });
    }

    /// Buat file `.dim` baru berisi contoh kecil, lalu buka sebagai file utama.
    fn new_file(&mut self, _: &NewFile, window: &mut Window, cx: &mut Context<Self>) {
        self.guard(window, cx, |view, _, cx| {
            let folder = match &view.entry {
                Some(_) => view.root(),
                None => std::env::home_dir().unwrap_or_default(),
            };
            let picked = cx.prompt_for_new_path(&folder, Some("model.dim"));
            cx.spawn(async move |this, cx| {
                let Ok(Ok(Some(path))) = picked.await else { return };
                this.update(cx, |view, cx| {
                    // Panel simpan sudah menanyakan soal menimpa file yang ada.
                    match std::fs::write(&path, STARTER) {
                        Ok(()) => view.open(path, cx),
                        Err(e) => {
                            view.alert = Some(format!("Tidak bisa membuat {}: {e}", path.display()));
                            cx.notify();
                        }
                    }
                })
                .ok();
            })
            .detach();
        });
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        self.pointer = event.position;
        if self.popover.take().is_some() {
            cx.notify();
        }
        if self.connect.is_some() || self.moving.is_some() {
            // Panah sedang ditarik atau elemen sedang dipindah: klik ini memilih tujuannya (lihat `mouse_up`).
            return;
        }
        if event.modifiers.alt
            && let Some(from) = self.box_at(event.position).map(str::to_string)
        {
            // Option-seret dari satu kotak: tarik panah.
            self.connect = Some(from);
            cx.notify();
            return;
        }
        self.drag = Some(Drag {
            last: event.position,
            travelled: 0.0,
        });
    }

    fn mouse_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.pointer = event.position;
        if self.connect.is_some() {
            cx.notify();
            return;
        }
        if event.pressed_button != Some(MouseButton::Left) {
            self.drag = None;
        }
        if let Some(drag) = &mut self.drag {
            let dx = f32::from(event.position.x - drag.last.x);
            let dy = f32::from(event.position.y - drag.last.y);
            drag.travelled += dx.abs() + dy.abs();
            drag.last = event.position;
            if drag.travelled > CLICK_SLOP {
                self.camera.pan(dx, dy);
                cx.notify();
            }
            return;
        }
        let hover = self.toggle_target(event.position).map(str::to_string);
        if hover != self.hover_box {
            self.hover_box = hover;
            cx.notify();
        }
    }

    fn mouse_up(&mut self, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.moving.take() {
            let result = match self.box_at(event.position).map(str::to_string) {
                Some(to) => self.move_element(&id, &to, cx).map(|_| ()),
                None => Err("Tidak ada elemen di situ. Klik elemen tujuannya.".into()),
            };
            self.attempt(result, cx);
            return;
        }
        if let Some(from) = self.connect.take() {
            cx.notify();
            if let Some(to) = self.box_at(event.position).map(str::to_string)
                && to != from
            {
                self.open_popover(Popover::Relation { from, to }, event.position, window, cx);
            }
            return;
        }
        let Some(drag) = self.drag.take() else { return };
        if drag.travelled <= CLICK_SLOP
            && let Some(id) = self.toggle_target(event.position).map(str::to_string)
        {
            self.toggle(&id, cx);
        }
    }

    fn scroll(&mut self, event: &ScrollWheelEvent, _: &mut Window, cx: &mut Context<Self>) {
        let (dx, dy) = match event.delta {
            ScrollDelta::Pixels(p) => (f32::from(p.x), f32::from(p.y)),
            ScrollDelta::Lines(l) => (l.x * 20.0, l.y * 20.0),
        };
        if event.modifiers.platform {
            let anchor = (f32::from(event.position.x), f32::from(event.position.y));
            self.camera.zoom_at((dy * 0.004).exp(), anchor);
        } else {
            self.camera.pan(dx, dy);
        }
        cx.notify();
    }

    fn pinch(&mut self, event: &PinchEvent, _: &mut Window, cx: &mut Context<Self>) {
        let anchor = (f32::from(event.position.x), f32::from(event.position.y));
        self.camera.zoom_at(1.0 + event.delta, anchor);
        cx.notify();
    }
}

fn button(id: impl Into<ElementId>, label: impl Into<SharedString>, pressed: bool, t: &Theme) -> Stateful<Div> {
    // Tombol kapsul tanpa garis: polos sampai di-hover, dan yang sedang aktif berlatar abu dengan teks tebal.
    let (bg, hover) = if pressed {
        (t.hover, t.hover)
    } else {
        (t.surface, t.fill)
    };
    let ink = t.ink;
    div()
        .id(id)
        .tab_index(0)
        .h(px(28.0))
        .px(px(12.0))
        .flex()
        .flex_none()
        .items_center()
        .rounded(px(14.0))
        .border_1()
        .border_color(bg)
        .bg(bg)
        .text_color(t.ink)
        .when(pressed, |s| s.font_weight(FontWeight::SEMIBOLD))
        .cursor_pointer()
        .hover_style(move |s| s.bg(hover))
        .focus_visible_style(move |s| s.border_color(ink).bg(hover))
        .child(label.into())
}

/// Panel mengambang: permukaan solid bersudut 20 dengan garis rambut dan bayangan lembut.
fn panel(t: &Theme) -> Div {
    div()
        .absolute()
        .occlude()
        .bg(t.surface)
        .border_color(t.rule)
        .border_1()
        .rounded(px(20.0))
        .shadow_lg()
}

fn heading(text: &'static str, t: &Theme) -> Div {
    div()
        .text_size(px(11.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(t.muted)
        .child(text)
}

/// Logo dan nama app, sama dengan kepala panel di editor web.
fn brand(t: &Theme) -> Div {
    let (ink, route) = (t.ink, t.route);
    div()
        .pl(px(4.0))
        .flex()
        .items_center()
        .gap(px(8.0))
        .child(
            canvas(
                |_, _, _| {},
                move |bounds, _, window, _| paint_logo(bounds, ink, route, window),
            )
            .size(px(20.0)),
        )
        .child(
            div()
                .text_size(px(15.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(t.ink)
                .child("dim"),
        )
}

impl MapView {
    fn toolbar(&self, t: &Theme, cx: &mut Context<Self>) -> Div {
        let name = self
            .entry
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string());
        let rule = || div().w(px(1.0)).h(px(16.0)).bg(t.rule);
        let mut bar = panel(t)
            .top(px(MARGIN))
            .left(px(MARGIN))
            .p(px(8.0))
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(brand(t))
            .child(rule())
            .child(
                div()
                    .px(px(4.0))
                    .font_family(FONT_MONO)
                    .text_size(px(12.0))
                    .text_color(t.ink)
                    .child(name.unwrap_or_else(|| "Belum ada file".into())),
            )
            .child(
                button("open", "Buka file…", false, t).on_click(cx.listener(|view, _, window, cx| {
                    view.open_file(&OpenFile, window, cx);
                })),
            )
            .child(
                button("code-toggle", "Kode", self.code_open, t)
                    .on_click(cx.listener(|view, _, _, cx| view.toggle_code(cx))),
            );
        if self.scene.is_none() {
            return bar;
        }

        // Z1–Z4 mengubah isi peta. Ukuran tampilan ada di kapsul bawah, supaya keduanya tidak tertukar.
        let mut levels = div().flex().items_center().gap(px(4.0)).child(heading("Level", t));
        for l in &LEVELS {
            let level = l.level;
            levels = levels.child(
                button(
                    ("level", level as usize),
                    format!("Z{level} {}", l.label),
                    self.level == Some(level),
                    t,
                )
                .on_click(cx.listener(move |view, _, _, cx| view.set_level(level, cx))),
            );
        }
        bar =
            bar.child(rule())
                .child(levels)
                .child(rule())
                .child(
                    button("add-element", "+ Elemen", false, t).on_click(cx.listener(|view, _, window, cx| {
                        let what = Popover::Add {
                            parent: None,
                            kinds: child_kinds(None),
                            kind: 0,
                        };
                        let at = point(
                            px(MARGIN + CODE_WIDTH + MARGIN * 2.0),
                            px(MARGIN + TOOLBAR_HEIGHT + MARGIN),
                        );
                        match view.editable_model().map(|_| ()) {
                            Ok(()) => view.open_popover(what, at, window, cx),
                            Err(message) => view.attempt::<()>(Err(message), cx),
                        }
                    })),
                );
        bar
    }

    /// Kapsul ukuran di bawah, di tengah ruang peta yang bebas. Saat panah sedang ditarik, petunjuknya di atasnya.
    fn bottom(&self, t: &Theme, cx: &mut Context<Self>) -> Div {
        let insets = self.insets();
        let zoom = panel(t)
            .relative()
            .p(px(8.0))
            .flex()
            .items_center()
            .gap(px(4.0))
            .child(
                button("zoom-out", "−", false, t).on_click(cx.listener(|view, _, window, cx| {
                    view.zoom_by(1.0 / 1.25, window, cx);
                })),
            )
            .child(
                div()
                    .w(px(44.0))
                    .text_size(px(12.0))
                    .font_family(FONT_MONO)
                    .text_color(t.text)
                    .flex()
                    .justify_center()
                    .child(format!("{:.0}%", self.camera.zoom * 100.0)),
            )
            .child(
                button("zoom-in", "+", false, t).on_click(cx.listener(|view, _, window, cx| {
                    view.zoom_by(1.25, window, cx);
                })),
            )
            .child(
                button("fit", "Pas ke layar", false, t).on_click(cx.listener(|view, _, _, cx| {
                    view.fit_pending = true;
                    cx.notify();
                })),
            );
        let mut column = div()
            .absolute()
            .left(px(insets.left))
            .right(px(insets.right))
            .bottom(px(MARGIN))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(8.0));
        let hint = match (&self.connect, &self.moving) {
            (Some(from), _) => Some(format!(
                "Panah dari {}: pilih elemen tujuannya. Esc untuk batal.",
                self.node_name(from)
            )),
            (_, Some(id)) => Some(format!(
                "Pindahkan {}: klik elemen yang akan jadi tempat barunya. Esc untuk batal.",
                self.node_name(id)
            )),
            _ => None,
        };
        if let Some(hint) = hint {
            column = column.child(
                panel(t)
                    .relative()
                    .px(px(12.0))
                    .py(px(8.0))
                    .text_color(t.ink)
                    .child(hint),
            );
        }
        column.child(zoom)
    }

    /// Popover edit di peta: tambah elemen, atau label untuk panah baru.
    fn popover_panel(&self, t: &Theme, window: &Window, cx: &mut Context<Self>) -> Option<Div> {
        let (what, at) = self.popover.as_ref()?;
        let view = window.viewport_size();
        let x = f32::from(at.x)
            .min(f32::from(view.width) - POPOVER_WIDTH - MARGIN)
            .max(MARGIN);
        let y = f32::from(at.y).min(f32::from(view.height) - 200.0).max(MARGIN);
        let title = |text: String| div().text_color(t.ink).font_weight(FontWeight::SEMIBOLD).child(text);
        let meta = |text: String| div().text_size(px(12.0)).text_color(t.muted).child(text);
        let field = |placeholder: &'static str| {
            text_input("popover-input")
                .state(self.input.downgrade())
                .placeholder(placeholder)
                .placeholder_color(t.muted)
                .caret_color(t.ink)
                .selection_color(t.selection)
                .caret_blink_interval_500ms()
                .w_full()
                .h(px(28.0))
                .px(px(8.0))
                .py(px(4.0))
                .rounded(px(8.0))
                .border_1()
                .border_color(t.place_border)
                .bg(t.paper)
                .text_color(t.ink)
                .line_height(px(18.0))
                .whitespace_nowrap()
        };
        let confirm = |label: &'static str, cx: &mut Context<Self>| {
            div()
                .flex()
                .gap(px(4.0))
                .child(
                    button("popover-ok", label, true, t)
                        .on_click(cx.listener(|view, _, window, cx| view.submit(window, cx))),
                )
                .child(
                    button("popover-cancel", "Batal", false, t)
                        .on_click(cx.listener(|view, _, window, cx| view.cancel(window, cx))),
                )
        };
        let mut pop = panel(t)
            .left(px(x))
            .top(px(y))
            .w(px(POPOVER_WIDTH))
            .p(px(12.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .key_context("Popover");
        match what {
            Popover::Add { parent, kinds, kind } => {
                pop = pop.child(title(match parent {
                    Some(id) if kinds.is_empty() => self.node_name(id),
                    Some(id) => format!("Di dalam {}", self.node_name(id)),
                    None => "Elemen baru".to_string(),
                }));
                if kinds.is_empty() {
                    pop = pop.child(meta("Elemen ini tidak bisa punya isi.".into()));
                } else {
                    let mut choices = div().flex().items_center().gap(px(4.0)).child(heading("Jenis", t));
                    for (i, name) in kinds.iter().enumerate() {
                        let label = format!("{}{}", name[..1].to_uppercase(), &name[1..]);
                        choices = choices.child(button(("kind", i), label, i == *kind, t).on_click(cx.listener(
                            move |view, _, window, cx| {
                                if let Some((Popover::Add { kind, .. }, _)) = &mut view.popover {
                                    *kind = i;
                                }
                                let focus = view.input.read(cx).focus_handle(cx);
                                window.focus(&focus, cx);
                                cx.notify();
                            },
                        )));
                    }
                    pop = pop.child(choices).child(field("Nama")).child(confirm("Tambah", cx));
                }
                pop = match parent {
                    Some(id) => {
                        let at = *at;
                        let (rename, moving, from, delete) = (id.clone(), id.clone(), id.clone(), id.clone());
                        // Dua kolom sama lebar: lebar dalam popover (tanpa padding dan garis) dibagi dua.
                        let cell = (POPOVER_WIDTH - 2.0 - 24.0 - 4.0) / 2.0;
                        let button = |id: &'static str, label: &'static str| button(id, label, false, t).w(px(cell));
                        pop.child(div().h(px(1.0)).bg(t.rule)).child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap(px(4.0))
                                .child(button("popover-rename", "Ganti nama…").on_click(cx.listener(
                                    move |view, _, window, cx| {
                                        view.open_popover(Popover::Rename { id: rename.clone() }, at, window, cx)
                                    },
                                )))
                                .child(
                                    button("popover-move", "Pindahkan…")
                                        .on_click(cx.listener(move |view, _, _, cx| view.start_move(&moving, cx))),
                                )
                                .child(button("popover-connect", "Tarik panah").on_click(cx.listener(
                                    move |view, _, window, cx| view.start_connect(from.clone(), window, cx),
                                )))
                                .child(button("popover-delete", "Hapus…").on_click(cx.listener(
                                    move |view, _, window, cx| {
                                        view.open_popover(Popover::Delete { id: delete.clone() }, at, window, cx)
                                    },
                                ))),
                        )
                    }
                    None => pop.child(meta(
                        "Klik kanan sebuah kotak untuk menambah isinya, mengganti nama, memindah, menghapus, atau menarik panah darinya.".into(),
                    )),
                };
            }
            Popover::Rename { id } => {
                pop = pop
                    .child(title(format!("Ganti nama {}", self.node_name(id))))
                    .child(field("Nama"))
                    .child(meta(format!(
                        "Id-nya tetap {id}, jadi panah ke elemen ini tetap tersambung."
                    )))
                    .child(confirm("Ganti nama", cx));
            }
            Popover::Delete { id } => {
                let (inside, edges) = self.delete_reach(id);
                let reach = match (inside, edges) {
                    (0, 0) => "Tidak ada isi atau panah yang ikut terhapus.".to_string(),
                    (0, e) => format!("{e} panah yang menyentuhnya ikut terhapus."),
                    (i, 0) => format!("{i} isinya ikut terhapus."),
                    (i, e) => format!("{i} isinya dan {e} panah yang menyentuhnya ikut terhapus."),
                };
                pop = pop
                    .child(title(format!("Hapus {}?", self.node_name(id))))
                    .child(meta(format!("{reach} Bisa diurungkan dengan ⌘Z.")))
                    .child(confirm("Hapus", cx));
            }
            Popover::Label { edge } => {
                let ends = self
                    .model
                    .as_ref()
                    .and_then(|m| m.edges.iter().find(|e| &e.id == edge))
                    .map(|e| format!("{} → {}", self.node_name(&e.from), self.node_name(&e.to)))
                    .unwrap_or_default();
                pop = pop
                    .child(title(format!("Label panah {ends}")))
                    .child(field("Label, boleh kosong"))
                    .child(confirm("Simpan label", cx));
            }
            Popover::Relation { from, to } => {
                pop = pop
                    .child(title(format!(
                        "Panah {} → {}",
                        self.node_name(from),
                        self.node_name(to)
                    )))
                    .child(field("Label, boleh kosong"))
                    .child(confirm("Tambah panah", cx));
            }
        }
        Some(pop)
    }

    fn side(&self, scene: &Scene, t: &Theme, cx: &mut Context<Self>) -> Stateful<Div> {
        let mut side = panel(t)
            .id("side")
            .top(px(MARGIN))
            .right(px(MARGIN))
            .bottom(px(MARGIN))
            .w(px(SIDE_WIDTH))
            .p(px(12.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .overflow_y_scroll();

        let ends = |route: usize| format!("{} → {}", scene.edges[route].from, scene.edges[route].to);
        let meta = |text: String| div().text_size(px(11.5)).text_color(t.muted).child(text);

        if !scene.flows.is_empty() {
            side = side.child(heading("Alur", t));
            for (i, f) in scene.flows.iter().enumerate() {
                let id = f.id.clone();
                side = side.child(
                    button(("flow", i), f.name.clone(), f.selected, t)
                        .justify_between()
                        .gap(px(8.0))
                        .child(div().text_size(px(11.5)).child(format!("{} step", f.steps)))
                        .on_click(cx.listener(move |view, _, _, cx| view.toggle_flow(&id, cx))),
                );
            }
            if let Some(detail) = &scene.flow {
                if let Some(description) = &detail.description {
                    side = side.child(meta(description.clone()));
                }
                for (i, step) in detail.steps.iter().enumerate() {
                    side = side.child(
                        div()
                            .flex()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .flex_none()
                                    .w(px(22.0))
                                    .h(px(20.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(6.0))
                                    .bg(t.route)
                                    .text_color(t.on_route)
                                    .font_family(FONT_MONO)
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child((i + 1).to_string()),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .text_color(t.ink)
                                    .child(ends(step.route))
                                    .child(meta(step.meta.clone())),
                            ),
                    );
                }
                if detail.hidden > 0 {
                    side = side.child(meta(format!(
                        "{} step tidak tampil karena relasinya berada di dalam satu elemen di level ini.",
                        detail.hidden
                    )));
                }
            }
            side = side.child(div().h(px(1.0)).flex_none().bg(t.rule));
        }

        side = side.child(heading("Panah", t));
        if scene.edges.is_empty() {
            return side.child(meta(
                "Tidak ada relasi antar elemen yang terlihat di level ini. Semua relasi berada di dalam satu elemen; buka elemen itu untuk melihatnya.".into(),
            ));
        }
        for (i, e) in scene.edges.iter().enumerate() {
            let pinned = self.pinned == Some(i);
            let hover = t.fill;
            let ink = t.ink;
            side = side.child(
                div()
                    .id(("route", i))
                    .tab_index(0)
                    .flex()
                    .flex_col()
                    .flex_none()
                    .px(px(8.0))
                    .py(px(6.0))
                    .rounded(px(8.0))
                    .border_1()
                    // Panah yang disematkan: garis vermilion, sama dengan warnanya di peta.
                    .border_color(if pinned { t.route } else { t.surface })
                    .text_color(t.ink)
                    .cursor_pointer()
                    .hover_style(move |s| s.bg(hover))
                    .focus_visible_style(move |s| s.border_color(ink).bg(hover))
                    .child(ends(i))
                    .child(meta(if pinned {
                        format!("disematkan · {}", e.meta)
                    } else {
                        e.meta.clone()
                    }))
                    .on_hover(cx.listener(move |view, hovered: &bool, _, cx| {
                        let next = hovered.then_some(i);
                        if *hovered || view.hover_route == Some(i) {
                            view.hover_route = next;
                            cx.notify();
                        }
                    }))
                    .on_click(cx.listener(move |view, _, _, cx| view.toggle_pin(i, cx))),
            );
            if !pinned {
                continue;
            }
            // Panah yang disematkan: relasi aslinya bisa diganti label atau dihapus.
            for (j, e) in self.route_relations(i).into_iter().enumerate() {
                let (relabel, remove) = (e.id.clone(), e.id.clone());
                side = side.child(
                    div()
                        .id(("relation", j))
                        .flex()
                        .flex_col()
                        .flex_none()
                        .gap(px(4.0))
                        .px(px(8.0))
                        .child(
                            div()
                                .text_color(t.ink)
                                .child(e.label.clone().unwrap_or_else(|| "Tanpa label".into())),
                        )
                        .child(meta(format!(
                            "{} → {} · {}",
                            self.node_name(&e.from),
                            self.node_name(&e.to),
                            e.span.file
                        )))
                        .child(
                            div()
                                .flex()
                                .gap(px(4.0))
                                .child(button(("relation-label", j), "Label…", false, t).on_click(cx.listener(
                                    move |view, event: &ClickEvent, window, cx| {
                                        let width = window.viewport_size().width;
                                        let at = point(
                                            width - px(SIDE_WIDTH + MARGIN * 2.0 + POPOVER_WIDTH),
                                            event.position().y,
                                        );
                                        let what = Popover::Label { edge: relabel.clone() };
                                        view.open_popover(what, at, window, cx);
                                    },
                                )))
                                .child(button(("relation-delete", j), "Hapus", false, t).on_click(cx.listener(
                                    move |view, _, _, cx| {
                                        let result = view.delete_relation(&remove, cx);
                                        view.attempt(result, cx);
                                    },
                                ))),
                        ),
                );
            }
        }
        side
    }

    /// Satu kalimat tentang keadaan sekarang: gagal simpan, file tidak terbaca, peta usang, atau jumlah error.
    fn note(&self) -> Option<String> {
        let errors = self.problems.iter().filter(|p| p.error).count();
        if let Some(message) = &self.alert {
            Some(message.clone())
        } else if let Some(message) = &self.read_error {
            let name = self.entry.as_ref().map(|p| p.display().to_string()).unwrap_or_default();
            Some(format!("Tidak bisa membaca {name}: {message}"))
        } else if self.stale {
            Some(format!(
                "Peta menampilkan versi valid terakhir. Perbaiki {errors} error untuk memperbarui."
            ))
        } else if errors > 0 {
            Some(format!("Peta muncul setelah {errors} error diperbaiki."))
        } else {
            None
        }
    }

    /// Keterangan keadaan dan daftar error serta warning. Klik satu masalah membawa kursor ke tempatnya.
    fn problem_rows(&self, t: &Theme, cx: &mut Context<Self>) -> Vec<Stateful<Div>> {
        let mut rows = Vec::new();
        if let Some((notice, _, undone)) = &self.notice {
            let (label, again) = if *undone {
                ("Ulangi", !self.redo.is_empty())
            } else {
                ("Urungkan", !self.undo.is_empty())
            };
            let undone = *undone;
            rows.push(
                div()
                    .id("notice")
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(div().flex_1().min_w(px(0.0)).text_color(t.ink).child(notice.clone()))
                    .when(again, |row| {
                        row.child(button("notice-undo", label, false, t).on_click(cx.listener(
                            move |view, _, _, cx| match undone {
                                true => view.redo(cx),
                                false => view.undo(cx),
                            },
                        )))
                    }),
            );
        }
        for (i, buffer) in self.buffers.iter().enumerate().filter(|(_, b)| b.conflict.is_some()) {
            let (use_disk, keep) = (buffer.name.clone(), buffer.name.clone());
            rows.push(
                div()
                    .id(("conflict", i))
                    .flex()
                    .flex_col()
                    .flex_none()
                    .gap(px(8.0))
                    .child(div().text_color(t.ink).font_weight(FontWeight::SEMIBOLD).child(format!(
                        "{} berubah di disk selagi ada ketikan yang belum disimpan.",
                        buffer.name
                    )))
                    .child(
                        div()
                            .flex()
                            .gap(px(4.0))
                            .child(button(("use-disk", i), "Pakai versi disk", false, t).on_click(
                                cx.listener(move |view, _, _, cx| view.resolve_conflict(&use_disk, true, cx)),
                            ))
                            .child(
                                button(("keep-mine", i), "Pertahankan ketikanku", false, t).on_click(
                                    cx.listener(move |view, _, _, cx| view.resolve_conflict(&keep, false, cx)),
                                ),
                            ),
                    ),
            );
        }
        if let Some(note) = self.note() {
            rows.push(
                div()
                    .id("note")
                    .flex_none()
                    .text_color(t.ink)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(note),
            );
        }
        for (i, p) in self.problems.iter().enumerate() {
            // Error dan warning dibedakan dengan label teks, bukan warna saja.
            let (label, color) = if p.error {
                ("Error", t.error)
            } else {
                ("Peringatan", t.muted)
            };
            let (hover, ink) = (t.fill, t.ink);
            let (file, offset) = (p.file.clone(), p.offset);
            rows.push(
                div()
                    .id(("problem", i))
                    .tab_index(0)
                    .flex()
                    .flex_col()
                    .flex_none()
                    .mx(px(-8.0))
                    .px(px(8.0))
                    .py(px(4.0))
                    .rounded(px(8.0))
                    .border_1()
                    .border_color(t.surface)
                    .cursor_pointer()
                    .hover_style(move |s| s.bg(hover))
                    .focus_visible_style(move |s| s.border_color(ink).bg(hover))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(11.5))
                            .text_color(color)
                            .child(format!("{label} {} · {}", p.code, p.at)),
                    )
                    .child(div().text_color(t.text).child(p.message.clone()))
                    .on_click(cx.listener(move |view, _, window, cx| view.jump(&file, offset, window, cx))),
            );
        }
        rows
    }

    /// Kotak status di kiri bawah, dipakai saat panel kode ditutup.
    fn status(&self, t: &Theme, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let rows = self.problem_rows(t, cx);
        if rows.is_empty() || self.code_shown() {
            return None;
        }
        Some(
            panel(t)
                .id("status")
                .left(px(MARGIN))
                .bottom(px(MARGIN))
                .w(px(460.0))
                .max_h(px(260.0))
                .p(px(12.0))
                .flex()
                .flex_col()
                .gap(px(4.0))
                .overflow_y_scroll()
                .children(rows),
        )
    }

    /// Panel kode di kiri: tab file, editor teks, daftar masalah, dan baris simpan.
    fn code(&self, t: &Theme, cx: &mut Context<Self>) -> Option<Div> {
        if !self.code_shown() {
            return None;
        }
        let rule = || div().h(px(1.0)).flex_none().bg(t.rule);
        let active = self.active.min(self.buffers.len() - 1);
        let mut files = div()
            .id("files")
            .flex()
            .flex_1()
            .min_w(px(0.0))
            .items_center()
            .gap(px(4.0))
            .overflow_x_scroll()
            .track_scroll(&self.tab_scroll);
        for (i, buffer) in self.buffers.iter().enumerate() {
            let dirty = buffer.text.read(cx).as_str() != buffer.saved;
            // Titik di depan nama: file ini punya perubahan yang belum disimpan.
            let label = if dirty {
                format!("• {}", buffer.name)
            } else {
                buffer.name.clone()
            };
            files = files.child(
                button(("file", i), label, i == active, t)
                    .font_family(FONT_MONO)
                    .text_size(px(12.0))
                    .on_click(cx.listener(move |view, _, _, cx| {
                        view.active = i;
                        cx.notify();
                    })),
            );
        }
        let tabs = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.0))
            .p(px(8.0))
            .child(files)
            .child(button("file-add", "+", false, t).on_click(cx.listener(|view, _, _, cx| view.add_file_dialog(cx))))
            .child(
                button("file-menu", "⋯", self.file_menu, t).on_click(cx.listener(|view, _, _, cx| {
                    view.file_menu = !view.file_menu;
                    cx.notify();
                })),
            );

        let buffer = &self.buffers[active];
        let text = buffer.text.read(cx).as_str().to_string();
        let marks = syntax::highlight(&text)
            .into_iter()
            .map(|(range, class)| {
                let (color, bold) = t.code(class);
                CodeMark { range, color, bold }
            })
            .collect();
        // Error bergaris bawah gelombang, peringatan lurus: tidak dibedakan dengan warna saja.
        let underlines = self
            .problems
            .iter()
            .filter(|p| p.file == buffer.name && p.end > p.offset && p.end <= text.len())
            .map(|p| CodeUnderline {
                range: p.offset..p.end,
                color: if p.error { t.error } else { t.muted },
                wavy: p.error,
            })
            .collect();
        let code = CodeText {
            text,
            marks,
            underlines,
            ink: t.ink,
            muted: t.code_muted,
            gutter: CODE_GUTTER,
            numbers: CODE_NUMBERS,
            top: CODE_PAD,
        };
        let state = buffer.text.clone();
        let editor = div()
            .relative()
            .flex_1()
            .min_h(px(0.0))
            .overflow_hidden()
            .font_family(FONT_MONO)
            .text_size(px(CODE_SIZE))
            .line_height(px(CODE_LINE))
            .child(
                // Teksnya transparan: yang terlihat digambar `paint_code` di atasnya, dengan warna sintaks.
                text_area(ElementId::Name(format!("code:{}", buffer.name).into()))
                    .state(buffer.text.downgrade())
                    .caret_blink_interval_500ms()
                    .caret_color(t.ink)
                    .selection_color(t.selection)
                    .absolute()
                    .top(px(CODE_PAD))
                    .left(px(CODE_GUTTER))
                    .right(px(0.0))
                    .bottom(px(0.0))
                    .text_color(transparent_black())
                    .whitespace_nowrap()
                    .overflow_scroll(),
            )
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, cx| paint_code(&code, &state, bounds, window, cx),
                )
                .absolute()
                .size_full(),
            );

        let dirty = self.is_dirty(cx);
        let mut panel = panel(t)
            .top(px(MARGIN + TOOLBAR_HEIGHT + MARGIN))
            .left(px(MARGIN))
            .bottom(px(MARGIN))
            .w(px(CODE_WIDTH))
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(tabs);
        if self.file_menu {
            let mut actions = div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(4.0))
                .px(px(8.0))
                .pb(px(8.0))
                .child(
                    button("file-rename", "Ganti nama…", false, t)
                        .on_click(cx.listener(|view, _, _, cx| view.rename_dialog(cx))),
                );
            actions = if active == 0 {
                actions.child(
                    div()
                        .px(px(8.0))
                        .text_size(px(12.0))
                        .text_color(t.muted)
                        .child("File utama tidak bisa dihapus dari sini."),
                )
            } else {
                actions.child(
                    button("file-delete", "Pindahkan ke Tong Sampah…", false, t)
                        .on_click(cx.listener(|view, _, window, cx| view.delete_dialog(window, cx))),
                )
            };
            panel = panel.child(actions);
        }
        panel = panel.child(rule()).child(editor);
        let rows = self.problem_rows(t, cx);
        if !rows.is_empty() {
            panel = panel.child(rule()).child(
                div()
                    .id("problems")
                    .flex()
                    .flex_col()
                    .flex_none()
                    .gap(px(4.0))
                    .max_h(px(200.0))
                    .px(px(16.0))
                    .py(px(12.0))
                    .overflow_y_scroll()
                    .children(rows),
            );
        }
        Some(
            panel.child(rule()).child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .p(px(8.0))
                    .pl(px(16.0))
                    .child(div().text_size(px(12.0)).text_color(t.muted).child(if dirty {
                        "Belum disimpan"
                    } else {
                        "Tersimpan"
                    }))
                    .child(
                        button("save", "Simpan  ⌘S", false, t)
                            .when(!dirty, |b| b.opacity(0.5))
                            .on_click(cx.listener(|view, _, _, cx| view.save(cx))),
                    ),
            ),
        )
    }

    fn empty(&self, t: &Theme, cx: &mut Context<Self>) -> Div {
        let (title, body) = if self.entry.is_none() {
            (
                "Buka file .dim untuk melihat petanya.",
                "Buka file yang sudah ada atau buat yang baru. Peta ikut berubah selagi kamu mengetik.",
            )
        } else if self.read_error.is_some() {
            (
                "File tidak terbaca.",
                "Sebabnya ada di kotak di kiri. Peta muncul begitu file bisa dibaca.",
            )
        } else {
            (
                "Belum ada peta untuk ditampilkan.",
                "File ini masih punya error. Daftarnya ada di kotak di kiri; peta muncul begitu semuanya diperbaiki.",
            )
        };
        let mut message = div()
            .max_w(px(420.0))
            .flex()
            .flex_col()
            .items_start()
            .gap(px(10.0))
            .child(
                div()
                    .text_size(px(18.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.ink)
                    .child(title),
            )
            .child(div().text_color(t.text).child(body));
        if self.entry.is_none() {
            message = message.child(
                div()
                    .flex()
                    .gap(px(8.0))
                    .child(
                        button("open-empty", "Buka file…", true, t).on_click(cx.listener(|view, _, window, cx| {
                            view.open_file(&OpenFile, window, cx);
                        })),
                    )
                    .child(
                        button("new-empty", "File baru…", false, t).on_click(cx.listener(|view, _, window, cx| {
                            view.new_file(&NewFile, window, cx);
                        })),
                    ),
            );
        }
        // Tanpa peta, pesan berada di tengah ruang yang tidak tertutup panel kode.
        let left = self.insets().left;
        div()
            .absolute()
            .top(px(0.0))
            .bottom(px(0.0))
            .right(px(0.0))
            .left(px(if self.code_shown() { left } else { 0.0 }))
            .flex()
            .items_center()
            .justify_center()
            .child(message)
    }
}

impl Render for MapView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = Theme::for_appearance(self.appearance.unwrap_or_else(|| window.appearance()));
        if self.titled != self.entry {
            let name = self
                .entry
                .as_ref()
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().to_string());
            window.set_window_title(&name.map_or_else(|| "dim".to_string(), |n| format!("{n} · dim")));
            self.titled = self.entry.clone();
        }
        if self.fit_pending
            && let Some(scene) = &self.scene
        {
            let view = window.viewport_size();
            let view = (f32::from(view.width), f32::from(view.height));
            self.camera = Camera::fit((scene.width, scene.height), view, self.insets());
            self.fit_pending = false;
        }
        let tab = self.buffers.get(self.active).map(|b| b.name.clone());
        if tab != self.scrolled_tab {
            self.tab_scroll.scroll_to_item(self.active);
            self.scrolled_tab = tab;
        }
        let dirty = self.is_dirty(cx);
        if dirty != self.edited_shown {
            // Titik di tombol tutup jendela: tanda bawaan macOS untuk dokumen yang belum disimpan.
            window.set_window_edited(dirty);
            self.edited_shown = dirty;
        }

        let mut root = div()
            .id("root")
            .key_context("Map")
            .track_focus(&self.focus)
            .relative()
            .size_full()
            .bg(t.paper)
            .text_color(t.text)
            .font_family(FONT_UI)
            .text_size(px(13.0))
            .on_action(cx.listener(Self::open_file))
            .on_action(cx.listener(Self::new_file))
            .on_action(cx.listener(|view, _: &Save, _, cx| view.save(cx)))
            .on_action(cx.listener(|view, _: &ToggleCode, _, cx| view.toggle_code(cx)))
            .on_action(cx.listener(|view, _: &Indent, window, cx| view.indent(window, cx)))
            .on_action(cx.listener(|view, _: &Cancel, window, cx| view.cancel(window, cx)))
            .on_action(cx.listener(|view, _: &Submit, window, cx| view.submit(window, cx)))
            .on_action(cx.listener(|view, _: &Undo, _, cx| view.undo(cx)))
            .on_action(cx.listener(|view, _: &Redo, _, cx| view.redo(cx)))
            .on_action(cx.listener(|view, _: &Quit, window, cx| view.guard(window, cx, |_, _, cx| cx.quit())))
            .on_action(cx.listener(|view, _: &ZoomIn, window, cx| view.zoom_by(1.25, window, cx)))
            .on_action(cx.listener(|view, _: &ZoomOut, window, cx| view.zoom_by(1.0 / 1.25, window, cx)))
            .on_action(cx.listener(|view, _: &Fit, _, cx| {
                view.fit_pending = true;
                cx.notify();
            }))
            .on_action(cx.listener(|view, _: &Level1, _, cx| view.set_level(1, cx)))
            .on_action(cx.listener(|view, _: &Level2, _, cx| view.set_level(2, cx)))
            .on_action(cx.listener(|view, _: &Level3, _, cx| view.set_level(3, cx)))
            .on_action(cx.listener(|view, _: &Level4, _, cx| view.set_level(4, cx)))
            .on_action(cx.listener(|view, _: &PanLeft, _, cx| view.pan_by(PAN_STEP, 0.0, cx)))
            .on_action(cx.listener(|view, _: &PanRight, _, cx| view.pan_by(-PAN_STEP, 0.0, cx)))
            .on_action(cx.listener(|view, _: &PanUp, _, cx| view.pan_by(0.0, PAN_STEP, cx)))
            .on_action(cx.listener(|view, _: &PanDown, _, cx| view.pan_by(0.0, -PAN_STEP, cx)));

        if let Some(scene) = self.scene.clone() {
            let camera = self.camera;
            let route = self.hover_route.or(self.pinned);
            let hover = self.hover_box.clone();
            let painted = scene.clone();
            // Panah yang sedang ditarik: dari tengah kotak asal ke pointer.
            let link = self.connect.as_ref().and_then(|id| {
                let b = scene.boxes.iter().find(|b| &b.rect.id == id)?;
                let (x, y) = (b.rect.x + b.rect.w / 2.0, b.rect.y + b.rect.h / 2.0);
                Some((
                    point(px(camera.x + x * camera.zoom), px(camera.y + y * camera.zoom)),
                    self.pointer,
                ))
            });
            root = root
                .child(
                    div()
                        .id("map")
                        .absolute()
                        .size_full()
                        .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
                        .on_mouse_down(MouseButton::Right, cx.listener(Self::context_click))
                        .on_mouse_move(cx.listener(Self::mouse_move))
                        .on_mouse_up(MouseButton::Left, cx.listener(Self::mouse_up))
                        .on_scroll_wheel(cx.listener(Self::scroll))
                        .on_pinch(cx.listener(Self::pinch))
                        .child(
                            canvas(
                                |_, _, _| {},
                                move |bounds, _, window, cx| {
                                    let highlight = Highlight {
                                        route,
                                        hover: hover.as_deref(),
                                    };
                                    paint_scene(&painted, camera, &t, &highlight, bounds, window, cx);
                                    if let Some((from, to)) = link {
                                        paint_link(from, to, t.route, window);
                                    }
                                },
                            )
                            .size_full(),
                        ),
                )
                .child(self.side(&scene, &t, cx))
                .child(self.bottom(&t, cx));
        } else {
            root = root.child(self.empty(&t, cx));
        }
        // Sebelum ada file, satu-satunya langkah adalah membukanya; tombolnya ada di tengah.
        if self.entry.is_some() {
            root = root.child(self.toolbar(&t, cx));
        }
        root.children(self.code(&t, cx))
            .children(self.status(&t, cx))
            .children(self.popover_panel(&t, window, cx))
    }
}
