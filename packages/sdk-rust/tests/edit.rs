//! Edit lewat peta pada proyek 0.6: setiap rencana dikompilasi ulang dan hasilnya harus valid.
#![cfg(feature = "edit")]

mod common;

use std::collections::HashMap;

use dim::edit::{Base, Plan, carry, child_kinds, relation_ops};
use dim::load::MemLoader;
use dim::model::within;
use dim::model::{Model, Op};

const SHOP: &str = r#"dim "0.6";

person p "Pembeli";

system toko "Toko" {
  container web "Web" { role app; }

  container api "API" {
    role service;
    paradigm procedural;

    component order "Order" {
      description "Pesanan.";

      record pesanan "Pesanan" { description "Satu pesanan."; field id: uuid; }

      function simpan "simpan()" {
        description "Menyimpan pesanan.";
        param value: pesanan;
      }
    }
  }

  container db "DB" { role database; }
}

belanja: p -> toko.web "Belanja" { op use; }
pesan: toko.web -> toko.api.order.simpan { op call; }
tulis: toko.api.order.simpan -> toko.db "Simpan" { op write; data push toko.api.order.pesanan; }

flow beli "Beli" {
  step belanja;
  alt {
    case ok "Berhasil" { step pesan; step tulis; }
    case batal "Batal" { step belanja; }
  }
}

extend toko.api.order { tags pci; }

environment prod "Produksi" {
  node vm "VM" {
    deploy web toko.web { replicas 1; }
    deploy api toko.api { replicas 2; }
    deploy db toko.db { replicas 1; }
  }
}
"#;

fn compile(texts: &HashMap<String, String>) -> Model {
    let out = dim::compile_with("main.dim", &texts["main.dim"], &MemLoader::new(texts.clone()));
    assert!(!out.has_errors(), "{}\n{}", out.render_diagnostics(), texts["main.dim"]);
    out.model.unwrap()
}

fn files(main: &str) -> HashMap<String, String> {
    HashMap::from([
        ("dim.config".to_string(), common::CONFIG.to_string()),
        ("main.dim".to_string(), main.to_string()),
    ])
}

/// Model dan teks sesudah `plan` ditulis, sebagai dasar edit berikutnya.
fn applied(plan: &Plan, valid: &HashMap<String, String>) -> (Model, HashMap<String, String>) {
    let mut texts = valid.clone();
    texts.extend(plan.files.iter().cloned());
    (compile(&texts), texts)
}

fn after(plan: &Plan, valid: &HashMap<String, String>) -> Model {
    applied(plan, valid).0
}

macro_rules! base {
    ($model:expr, $valid:expr) => {
        Base {
            entry: "main.dim",
            valid: &$valid,
            model: &$model,
        }
    };
}

#[test]
fn nesting_follows_the_language() {
    assert_eq!(child_kinds(None), ["person", "system"]);
    assert_eq!(child_kinds(Some("system")), ["container"]);
    assert_eq!(child_kinds(Some("container")), ["component"]);
    assert_eq!(
        child_kinds(Some("component")),
        [
            "component",
            "module",
            "function",
            "class",
            "interface",
            "record",
            "alias"
        ]
    );
    assert_eq!(child_kinds(Some("class")), ["method", "constructor", "record", "alias"]);
    assert!(child_kinds(Some("person")).is_empty());
    assert!(child_kinds(Some("box")).is_empty());
}

#[test]
fn ops_follow_the_end_rules() {
    let valid = files(SHOP);
    let model = compile(&valid);
    let function = "toko.api.order.simpan";
    assert_eq!(relation_ops(&model, function, function), [Op::Call]);
    assert!(relation_ops(&model, "toko.api", function).is_empty());
    assert!(relation_ops(&model, function, "toko.api").is_empty());
    assert!(relation_ops(&model, "toko.api", "toko.api").is_empty());
    assert!(!relation_ops(&model, function, "toko.api.order.pesanan").contains(&Op::Implements));
    assert_eq!(relation_ops(&model, "p", "toko.web"), [Op::Use]);
    assert!(relation_ops(&model, "p", "toko.db").is_empty());
    assert_eq!(relation_ops(&model, "toko.api", "toko.db"), [Op::Write, Op::Read]);
    assert_eq!(
        relation_ops(&model, "toko.web", "toko.api.order.simpan"),
        [Op::Call, Op::Use]
    );
    assert_eq!(relation_ops(&model, "toko.web", "toko.api")[0], Op::Call);
}

#[test]
fn add_rename_and_relate() {
    let valid = files(SHOP);
    let model = compile(&valid);
    let b = base!(model, valid);

    let plan = b.add_element(Some("toko"), "container", "Admin Panel").unwrap();
    assert_eq!(plan.focus.as_deref(), Some("toko.adminPanel"));
    assert_eq!(plan.label.id, "Admin Panel ditambahkan.");
    assert!(
        plan.files[0]
            .1
            .contains("  container adminPanel \"Admin Panel\" {\n    role service;\n  }\n")
    );
    // Container baru di-`omit` di setiap environment supaya tetap valid (E701).
    assert!(
        plan.files[0].1.contains("omit ::toko.adminPanel;"),
        "{}",
        plan.files[0].1
    );
    assert!(
        after(&plan, &valid).environments[0]
            .omitted
            .contains(&"toko.adminPanel".to_string())
    );

    let plan = b
        .add_element(Some("toko.api.order"), "function", "Hapus Order")
        .unwrap();
    assert_eq!(plan.focus.as_deref(), Some("toko.api.order.hapusOrder"));
    let m = after(&plan, &valid);
    let added = m.element("toko.api.order.hapusOrder").unwrap();
    assert_eq!(added.keyword(), "function");
    assert_eq!(added.base().description.as_deref(), Some("Hapus Order."));

    let plan = b.add_element(None, "person", "Admin").unwrap();
    assert!(after(&plan, &valid).element("admin").is_some());
    // `repo` keyword, jadi id-nya diberi nomor.
    let plan = b.add_element(None, "system", "Repo").unwrap();
    assert_eq!(plan.focus.as_deref(), Some("repo2"));

    assert!(b.add_element(Some("toko"), "system", "X").is_err());
    assert!(b.add_element(None, "person", "  ").is_err());
    // `class` butuh paradigma `oop`; compiler menolak, pesannya ikut.
    let err = b.add_element(Some("toko.api.order"), "class", "Store").unwrap_err();
    assert!(err.id.contains("E301"), "{}", err.id);

    let plan = b.rename_element("toko.web", "Toko Web").unwrap();
    assert_eq!(after(&plan, &valid).element("toko.web").unwrap().name(), "Toko Web");
    assert!(b.rename_element("toko.web", "Web").unwrap().files.is_empty());
    // Tipe dirujuk lewat path, jadi nama tipe bebas diganti.
    let plan = b.rename_element("toko.api.order.pesanan", "Order Baru").unwrap();
    assert_eq!(plan.files.len(), 1);

    let plan = b.add_relation("p", "toko.web", Op::Use, "Lihat").unwrap();
    assert_eq!(plan.focus.as_deref(), Some("useWeb"));
    let m = after(&plan, &valid);
    let r = m.relation("useWeb").unwrap();
    assert_eq!(
        (r.from.as_str(), r.to.as_str(), r.label.as_deref()),
        ("p", "toko.web", Some("Lihat"))
    );
    assert!(b.add_relation("p", "p", Op::Use, "").is_err());
    // Orang tidak memanggil database (E405).
    assert!(b.add_relation("p", "toko.db", Op::Use, "").is_err());
}

#[test]
fn delete_takes_relations_steps_extends_and_deploys_with_it() {
    let valid = files(SHOP);
    let model = compile(&valid);
    let b = base!(model, valid);
    assert_eq!(b.delete_reach("toko.api"), (3, 2));

    let plan = b.delete_element("toko.api").unwrap();
    let text = &plan.files[0].1;
    for gone in ["pesan:", "tulis:", "step pesan", "extend toko.api", "deploy api"] {
        assert!(!text.contains(gone), "{gone}\n{text}");
    }
    // Cabang `ok` jadi kosong, jadi `alt` tinggal satu `case` dan berubah jadi `opt`.
    assert!(text.contains("opt batal \"Batal\" {\n    step belanja;\n  }"), "{text}");
    let m = after(&plan, &valid);
    assert!(!m.elements.iter().any(|e| within(e.id(), "toko.api")));
    assert_eq!(m.flows[0].all_steps().len(), 2);

    let plan = b.delete_relation("belanja").unwrap();
    let m = after(&plan, &valid);
    assert_eq!(m.relations.len(), 2);
    let text = &plan.files[0].1;
    assert!(text.contains("opt ok \"Berhasil\""), "{text}");

    // Yang masih dirujuk sebagai tipe tidak bisa dihapus otomatis.
    assert!(b.delete_element("toko.api.order.pesanan").is_err());
}

#[test]
fn move_rewrites_references_including_types_and_deploys() {
    let valid = files(SHOP);
    let model = compile(&valid);
    let b = base!(model, valid);

    let plan = b.add_element(Some("toko.web"), "component", "Bayar").unwrap();
    let (model, valid) = applied(&plan, &valid);
    let b = base!(model, valid);
    let plan = b.move_element("toko.api.order", "toko.web").unwrap_err();
    assert!(plan.id.contains("E213") || plan.id.contains("paradigm"), "{}", plan.id);

    let plan = b.move_element("toko.api.order.pesanan", "toko.web.bayar").unwrap();
    assert_eq!(plan.focus.as_deref(), Some("toko.web.bayar.pesanan"));
    let m = after(&plan, &valid);
    let tulis = m.relation("tulis").unwrap();
    assert_eq!(
        tulis.data[0].ty,
        dim::model::TypeRef::Ref("toko.web.bayar.pesanan".into())
    );
    assert!(m.element("toko.web.bayar.pesanan").is_some());

    assert!(b.move_element("toko.api", "toko.api.order").is_err());
    assert!(b.move_element("toko.web", "p").is_err());
}

#[test]
fn move_across_files_keeps_this_paths_and_outside_types() {
    let mut valid = files("dim \"0.6\";\nimport \"from/old.dim\";\nimport \"to/new.dim\";\n");
    valid.insert(
        "from/old.dim".into(),
        r#"dim "0.6";

system shop "Shop" {
  container api "API" {
    role service;
    paradigm procedural;

    component orders "Orders" {
      description "Orders.";

      record order "Order" { description "Order."; field id: uuid; }

      function call "call()" {
        description "Call.";
        returns order;
      }

      self: this.call -> this.call { op call; }
    }
  }
}
"#
        .into(),
    );
    valid.insert(
        "to/new.dim".into(),
        "dim \"0.6\";\n\nsystem target \"Target\" {\n  container api \"API\" { role service; paradigm procedural; }\n}\n".into(),
    );
    let model = compile(&valid);
    let b = base!(model, valid);
    let plan = b.move_element("shop.api.orders", "target.api").unwrap();
    let (model, texts) = applied(&plan, &valid);
    assert!(model.element("target.api.orders.order").is_some());
    assert!(
        texts["to/new.dim"].contains("self: this.call -> this.call"),
        "{}",
        texts["to/new.dim"]
    );
    assert!(
        texts["from/old.dim"].contains("  container api \"API\""),
        "{}",
        texts["from/old.dim"]
    );
    assert!(!texts["from/old.dim"].contains("orders"));
}

#[test]
fn removing_an_arrow_label_formats_only_the_arrow() {
    let main = "dim \"0.6\";\n\nperson  p \"P\";\nsystem  s \"S\";\nr : p->s \"Found\" { op use; }\n";
    let valid = files(main);
    let model = compile(&valid);
    let b = base!(model, valid);
    let plan = b.relabel_relation("r", "").unwrap();
    assert_eq!(
        plan.files[0].1,
        "dim \"0.6\";\n\nperson  p \"P\";\nsystem  s \"S\";\nr: p -> s {\n  op use;\n}\n"
    );
    let plan = b.relabel_relation("r", "Pakai").unwrap();
    assert_eq!(
        after(&plan, &valid).relation("r").unwrap().label.as_deref(),
        Some("Pakai")
    );
}

#[test]
fn a_plan_carries_over_typing_elsewhere_but_not_over_the_same_lines() {
    let valid = files(SHOP);
    let model = compile(&valid);
    let b = base!(model, valid);
    let plan = b.rename_element("toko.db", "Postgres").unwrap();
    // Ketikan yang merusak baris terakhir tidak menyentuh baris elemen itu.
    let mut typed = valid.clone();
    typed.insert("main.dim".into(), format!("{SHOP}system rusak {{\n"));
    let out = carry(&plan.what, &valid, &typed, plan.files.clone()).unwrap();
    assert!(out[0].1.contains("container db \"Postgres\""));
    assert!(out[0].1.ends_with("system rusak {\n"));
    // Ketikan di baris elemen itu sendiri membuatnya ditolak.
    let mut typed = valid.clone();
    typed.insert(
        "main.dim".into(),
        SHOP.replace("container db \"DB\"", "container db \"DB"),
    );
    assert!(carry(&plan.what, &valid, &typed, plan.files).is_err());
}

#[test]
fn menu_matches_compiler_for_every_pair_of_shop_elements() {
    let valid = files(SHOP);
    let model = compile(&valid);
    let loader = MemLoader::new(valid);
    for from in model.elements.iter().map(|e| e.id()) {
        for to in model.elements.iter().map(|e| e.id()) {
            let menu = relation_ops(&model, from, to);
            for &op in Op::ALL {
                let src = format!("{SHOP}\nprobe: {from} -> {to} {{ op {}; }}", op.as_str());
                let output = dim::compile_with("main.dim", &src, &loader);
                assert_eq!(
                    menu.contains(&op),
                    !output.has_errors(),
                    "{from} -> {to} {op:?}: {}",
                    output.render_diagnostics()
                );
            }
        }
    }
}
