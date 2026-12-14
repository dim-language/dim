//! `crates/dim-core/vocab.json` adalah salinan `dim_core::vocab` untuk grammar docs dan editor web. Tes ini gagal kalau
//! salinannya basi; `UPDATE_VOCAB=1 cargo test -p dim-core --test vocab` menulisnya ulang.

#[test]
fn vocab_json_is_current() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/vocab.json");
    let want = dim_core::vocab::to_json();
    if std::env::var_os("UPDATE_VOCAB").is_some() {
        std::fs::write(path, &want).unwrap();
        return;
    }
    let have = std::fs::read_to_string(path).unwrap_or_default();
    assert!(
        have == want,
        "crates/dim-core/vocab.json basi; jalankan `UPDATE_VOCAB=1 cargo test -p dim-core --test vocab`"
    );
}
