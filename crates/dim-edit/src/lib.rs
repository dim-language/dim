//! Edit lewat peta untuk dim: perubahan pada teks sumber `.dim` yang dibuat app, bukan diketik.
//!
//! [`ops`] merencanakan satu edit (menambah, mengganti nama, memindah, menghapus elemen dan relasi) dari
//! teks versi valid terakhir dan modelnya, lalu memeriksanya dengan compiler. [`text`] berisi bagian-bagian
//! kecilnya, dan juga dipakai untuk menjaga `import` saat file proyek berubah. Dipakai app Mac (`apps/mac`)
//! dan editor Exact (`apps/editor`).

pub mod ops;
pub mod text;

pub use ops::{Base, Plan, carry, child_kinds, within};
