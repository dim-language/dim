use std::{fs, path::PathBuf, process::Command};

struct Project(PathBuf);

impl Project {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("dim-symbols-{name}-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        let project = Self(path);
        project.write("dim.config", include_str!("../../docs/examples/symbols/dim.config"));
        project
    }

    fn write(&self, path: &str, text: &str) {
        fs::write(self.0.join(path), text).unwrap();
    }

    fn model(&self, file: &str, declarations: &str) {
        let body = declarations.replace("@file", &format!(r#"source {{ path "{file}"; }}"#));
        self.write(
            "main.dim",
            &format!(
                r#"dim "0.6";
system shop "Shop" {{
  source {{ root shopRepo; path "."; }}
  container api "API" {{
    role service;
    paradigm procedural oop;
    component orders "Orders" {{
      description "Handles orders.";
      {body}
    }}
  }}
}}"#
            ),
        );
    }

    fn check(&self, symbols: bool, expected_exit: i32) -> String {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_dim"));
        cmd.current_dir(&self.0)
            .args(["check", "main.dim", "--sources", "--root", "shopRepo=."]);
        if symbols {
            cmd.arg("--symbols");
        }
        let output = cmd.output().unwrap();
        assert!(output.stdout.is_empty());
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert_eq!(output.status.code(), Some(expected_exit), "{stderr}");
        stderr
    }

    fn passes(&self) {
        assert_eq!(self.check(true, 0), "");
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn checks_both_languages_in_one_project_only_when_requested() {
    let p = Project::new("mixed");
    p.write("main.dim", include_str!("../../docs/examples/symbols/main.dim"));
    let ts = include_str!("../../docs/examples/symbols/cart.ts");
    let rs = include_str!("../../docs/examples/symbols/orders.rs");
    p.write("cart.ts", ts);
    p.write("orders.rs", rs);
    p.passes();
    p.write("cart.ts", &ts.replace("quantity: number", "quantity: string"));
    p.write("orders.rs", &rs.replace("quantity: u32", "quantity: bool"));
    assert_eq!(p.check(false, 0), "");
    let errors = p.check(true, 1);
    for expected in [
        "shop.web.cart.preview",
        "cart.ts:",
        "shop.api.orders.item",
        "parameter 1 (quantity): expected int, got string",
        "field quantity: expected int, got bool",
        "orders.rs:",
        "main.dim:",
        "failed: 2 errors",
    ] {
        assert!(errors.contains(expected), "{errors}");
    }
}

const OBJECTS: &str = r#"
record item "Item" {
  description "An item.";
  @file
  field name: string;
  field labels: string[]?;
}
interface store "Store" {
  description "Storage contract.";
  @file
  method save "save()" {
    description "Persists items.";
    @file
    param items: item[];
    returns bool;
  }
}
class cache "Cache" {
  description "Caches items.";
  @file
  field count: int;
  method load "load()" {
    description "Loads the items.";
    @file
    async;
    param active: bool;
    returns item[];
  }
  method available "available()" {
    description "Checks availability.";
    @file
    static;
    returns bool;
  }
}"#;

#[test]
fn rust_struct_trait_and_impl_methods_are_scoped_to_their_owner() {
    let p = Project::new("rust");
    p.model("lib.rs", OBJECTS);
    let valid = r#"
struct Item { name: String, labels: Option<Vec<String>>, extra: i32 }
trait Store { fn save(&self, items: Vec<Item>) -> bool; }
struct Cache { count: usize }
impl Cache {
    async fn load(&self, active: bool) -> Vec<Item> { vec![] }
    fn available() -> bool { true }
}
struct Other;
impl Other { fn load(&self) {} }
"#;
    p.write("lib.rs", valid);
    p.passes();
    for (from, to, hint) in [
        ("name: String", "title: String", "missing field"),
        ("Vec<String>", "Vec<bool>", "incompatible field"),
        ("items: Vec<Item>", "items: bool", "store.save"),
        ("async fn load", "fn load", "cache.load"),
        ("async fn load", "async fn fetch", "missing method"),
        ("fn available()", "fn available(&self)", "cache.available"),
        ("count: usize", "count: bool", "cache"),
    ] {
        p.write("lib.rs", &valid.replace(from, to));
        let errors = p.check(true, 1);
        assert!(errors.contains(hint) && errors.contains("lib.rs"), "{errors}");
    }
}

#[test]
fn typescript_checks_properties_interfaces_and_class_methods() {
    let p = Project::new("typescript");
    p.model("orders.ts", OBJECTS);
    let valid = r#"
export type Item = { name: string; labels?: string[]; extra: boolean };
export interface Store { save(items: Array<Item>): boolean; }
export class Cache {
    count: number = 0;
    async load(active: boolean): Promise<Item[]> { return []; }
    static available(): boolean { return true; }
}
class Other { load(): void {} }
"#;
    p.write("orders.ts", valid);
    p.passes();
    p.write("orders.ts", &valid.replace("type Item =", "interface Item"));
    p.passes();
    for (from, to, hint) in [
        ("name: string", "title: string", "missing field"),
        ("labels?: string[]", "labels?: boolean[]", "incompatible field"),
        ("save(items: Array<Item>)", "save()", "store.save"),
        ("Promise<Item[]>", "Promise<boolean>", "cache.load"),
        ("async load", "async fetch", "missing method"),
        ("static available", "available", "cache.available"),
        ("count: number", "count: string", "cache"),
    ] {
        p.write("orders.ts", &valid.replace(from, to));
        let errors = p.check(true, 1);
        assert!(errors.contains(hint) && errors.contains("orders.ts"), "{errors}");
    }
}

#[test]
fn tsx_arrow_checks_the_declared_line_and_ignores_non_top_level_matches() {
    let p = Project::new("tsx");
    p.model(
        "cart.tsx",
        r#"function count "countItems()" {
        description "Counts items.";
        source { path "cart.tsx"; line 2; }
        param items: string[];
        returns int;
    }"#,
    );
    let valid = r#"const title = <h1>Cart</h1>;
export const countItems = (items: string[]): number => items.length;"#;
    p.write("cart.tsx", valid);
    p.passes();
    p.write("cart.tsx", &format!("\n{valid}"));
    let errors = p.check(true, 1);
    assert!(
        errors.contains("moved from line 2") && errors.contains("cart.tsx:3"),
        "{errors}"
    );
    p.write(
        "cart.tsx",
        "// function countItems() {}\nfunction nested() { function countItems() {} }",
    );
    let errors = p.check(true, 1);
    assert!(
        errors.contains("missing top-level") && errors.contains("countItems"),
        "{errors}"
    );
}

#[test]
fn ambiguous_or_unparseable_typescript_reports_unknown_without_executing_code() {
    let p = Project::new("unknown");
    p.model(
        "lib.ts",
        r#"function count "count()" {
        description "Counts items.";
        @file
        param paid: bool;
        returns int;
    }"#,
    );
    for source in [
        "throw new Error('do not run'); export function count(paid: boolean) { return 3; }",
        "export function count(paid: any): number { return 0; }",
        "export function count(paid: boolean): number; export function count(paid: boolean): number { return 0; }",
        "export function count(",
    ] {
        p.write("lib.ts", source);
        let warning = p.check(true, 0);
        assert!(
            warning.contains("unknown:") && warning.contains("lib.ts") && warning.contains("main.dim:"),
            "{source}: {warning}"
        );
    }
}

#[test]
fn explicit_implements_is_evidence_but_absence_in_one_file_is_inconclusive() {
    let p = Project::new("implements");
    for (file, declarations, implementation) in [
        (
            "lib.rs",
            "trait Store {} struct Cache;",
            "trait Store {} struct Cache; impl Store for Cache {}",
        ),
        (
            "lib.ts",
            "interface Store {} class Cache {}",
            "interface Store {} class Cache implements Store {}",
        ),
    ] {
        p.model(
            file,
            r#"
interface store "Store" { description "Storage."; @file }
class cache "Cache" { description "Cache."; @file }
contract: cache -> store { op implements; }"#,
        );
        p.write(file, declarations);
        let warning = p.check(true, 0);
        assert!(
            warning.contains("unknown:") && warning.contains("Store") && warning.contains("Cache"),
            "{warning}"
        );
        p.write(file, implementation);
        p.passes();
    }
}

#[test]
fn rust_conditional_or_generated_declarations_remain_inconclusive() {
    let p = Project::new("conditional");
    p.model(
        "lib.rs",
        r#"function count "Count orders" {
            description "Counts orders.";
            @file
            param paid: bool;
            returns int;
        }"#,
    );
    p.write("lib.rs", "pub fn count(paid: bool) -> usize { 0 }");
    p.passes();
    for source in [
        "#[cfg(test)] fn count(paid: String) -> bool { false }",
        "fn count<T>(paid: T) -> usize { 0 }",
        "make_counter!(count);",
        "pub fn count(",
    ] {
        p.write("lib.rs", source);
        let warning = p.check(true, 0);
        assert!(
            warning.contains("unknown:") && warning.contains("lib.rs"),
            "{source}: {warning}"
        );
    }
}

#[cfg(unix)]
#[test]
fn symbols_reject_a_source_link_outside_the_checkout() {
    let p = Project::new("symlink");
    let outside = Project::new("external");
    outside.write("lib.ts", "export function run(): void {}");
    std::os::unix::fs::symlink(outside.0.join("lib.ts"), p.0.join("lib.ts")).unwrap();
    p.model("lib.ts", r#"function run "run()" { description "Run."; @file }"#);
    let errors = p.check(true, 1);
    assert!(errors.contains("lib.ts") && errors.contains("checkout"), "{errors}");
}

#[test]
fn a_rust_trait_is_not_a_record_even_if_no_fields_are_modeled() {
    let p = Project::new("kind");
    p.model("lib.rs", r#"record item "Item" { description "An item."; @file }"#);
    p.write("lib.rs", "trait Item {}");
    let errors = p.check(true, 1);
    assert!(
        errors.contains("incompatible declaration") && errors.contains("Item"),
        "{errors}"
    );
}

impl Project {
    fn report(&self, extra: &[&str], code: i32) -> serde_json::Value {
        let output = Command::new(env!("CARGO_BIN_EXE_dim"))
            .current_dir(&self.0)
            .args(["check", "main.dim", "--sources", "--root", "shopRepo=.", "--json"])
            .args(extra)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(code), "{output:?}");
        assert!(output.stderr.is_empty(), "{output:?}");
        let doc: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(doc["schemaVersion"], 1);
        assert_eq!(doc["command"], "check");
        assert_eq!(doc["diagnostics"], serde_json::json!([]));
        doc["drift"].clone()
    }
}

#[test]
fn map_types_and_counts_are_per_declaration() {
    let p = Project::new("maps");
    for (file, code) in [
        (
            "lib.rs",
            "fn totals(items: &[String]) -> HashMap<String, Vec<i64>> { todo!() }",
        ),
        (
            "lib.rs",
            "fn totals(items: &[String]) -> BTreeMap<String, Vec<i64>> { todo!() }",
        ),
        (
            "lib.ts",
            "function totals(items: readonly string[]): Record<string, number[]> {return {}}",
        ),
    ] {
        p.model(
            file,
            r#"function totals "totals()" {
          description "Totals."; @file
          param items: string[];
          returns map<string, int[]>;
        }"#,
        );
        p.write(file, code);
        let report = p.report(&["--symbols"], 0);
        assert_eq!(
            report["symbols"],
            serde_json::json!({"checked":1,"unknown":0,"failed":0}),
            "{report}"
        );
        assert_eq!(report["paths"]["checked"], 2);
        p.write(file, &code.replace("i64", "bool").replace("number", "boolean"));
        let report = p.report(&["--symbols"], 1);
        assert_eq!(report["symbols"]["failed"], 1);
        assert!(report["errors"][0].as_str().unwrap().contains("return type"));
        p.write(file, "invalid source !!!");
        let report = p.report(&["--symbols"], 0);
        assert_eq!(report["symbols"]["unknown"], 1);
        assert_eq!(report["warnings"].as_array().unwrap().len(), 1);
    }
}

#[test]
fn openapi_follows_local_pointers_and_checks_nested_payloads() {
    let p = Project::new("nested");
    p.model(
        "lib.rs",
        r#"
        record item "Item" {description "One item."; field count: int;}
        endpoint save "Save" {
          description "Saves items."; http post "/items"; query paid: bool;
          body item[]; returns 200 map<string, int>;
        }"#,
    );
    let contract = serde_json::json!({
        "openapi":"3.1.0",
        "paths":{"/items":{"$ref":"#/components/pathItems/save"}},
        "components":{
            "pathItems":{"save":{
                "parameters":[{"name":"paid","in":"query","required":true,"schema":{"type":"integer"}}],
                "post":{
                    "parameters":[{"$ref":"#/components/parameters/paid"}],
                    "requestBody":{"$ref":"#/components/requestBodies/body"},
                    "responses":{"200":{"$ref":"#/components/responses/result"}}
                }
            }},
            "parameters":{"paid":{"in":"query","name":"paid","required":true,"schema":{"type":"boolean"}}},
            "requestBodies":{"body":{"required":true,"content":{"application/json":{"schema":{
                "type":"array","items":{"$ref":"#/components/schemas/Item"}
            }}}}},
            "schemas":{"Item":{"type":"object","required":["count"],"properties":{"count":{"type":"integer"}}}},
            "responses":{"result":{"content":{"application/json":{"schema":{
                "type":"object","additionalProperties":{"type":"integer"}
            }}}}}
        }
    });
    let check = |doc: &serde_json::Value, code| {
        p.write("api.json", &doc.to_string());
        p.report(&["--openapi", "api.json"], code)
    };
    assert_eq!(check(&contract, 0)["openapi"]["checked"], 1);
    let mut unresolved = contract.clone();
    unresolved["components"]["pathItems"]["save"]["post"]["parameters"][0]["$ref"] = "#/missing".into();
    assert_eq!(check(&unresolved, 0)["openapi"]["unknown"], 1);
    let mut changed = contract.clone();
    changed["components"]["schemas"]["Item"]["properties"]["count"]["type"] = "boolean".into();
    changed["components"]["responses"]["result"]["content"]["application/json"]["schema"]["additionalProperties"]["type"] =
        "boolean".into();
    let report = check(&changed, 1);
    assert_eq!(report["openapi"]["failed"], 1);
    assert_eq!(report["errors"].as_array().unwrap().len(), 2);
    assert!(report["errors"][0].as_str().unwrap().contains("response 200 value"));
    assert!(report["errors"][1].as_str().unwrap().contains("request body[].count"));
    for reference in [
        "#/components/schemas/Item",
        "#/missing",
        "https://example.invalid/item.json",
    ] {
        let mut changed = contract.clone();
        changed["components"]["schemas"]["Item"] = serde_json::json!({"$ref":reference});
        let report = check(&changed, 0);
        assert_eq!(report["openapi"]["unknown"], 1);
        assert_eq!(report["openapi"]["checked"], 0);
    }
}

fn orders_contract(p: &Project) -> serde_json::Value {
    p.write(
        "dim.config",
        concat!(
            include_str!("../../docs/examples/symbols/dim.config"),
            "\nscope saveOrders \"orders:write\";\n"
        ),
    );
    p.model(
        "api.rs",
        r#"
        auth bearer saveOrders;
        rate ip 20 per 1m;
        alias orderId "Order ID" {description "ID."; type uuid;}
        enum state "State" {description "State."; variant open; variant done;}
        record item "Item" {
            description "Order.";
            field id: orderId;
            field stage: state;
            field note: string?;
        }
        record missing "Missing" {description "Not found."; field resource: string;}
        record bad "Bad" {description "Bad input."; field reason: int;}
        endpoint save "Save" {
            description "Save.";
            http post "/orders/{id}";
            param id: uuid;
            query details: bool?;
            header "X-Token": string;
            cookie "version": int;
            body item;
            returns 201 item;
            sets header "X-Version";
            sets cookie "session" "Cookie";
            throws 400 missing;
            throws 400 bad;
        }"#,
    );
    serde_json::json!({
        "openapi":"3.1.0",
        "security":[{"Login":["orders:write"]}],
        "components":{
            "securitySchemes":{"Login":{"type":"oauth2"}},
            "schemas":{
                "Base":{"type":"object","required":["id"],"properties":{"id":{"type":"string","format":"uuid"}}},
                "Item":{"allOf":[{"$ref":"#/components/schemas/Base"},{
                    "type":"object","required":["stage","serverOnly"],
                    "properties":{
                        "serverOnly":{"type":"integer","readOnly":true},
                        "stage":{"type":"string","enum":["done","open"]},
                        "note":{"anyOf":[{"type":"string"},{"type":"null"}]}
                    }
                }]}
            }
        },
        "paths":{"/orders/{id}":{"post":{
            "parameters":[
                {"in":"path","name":"id","required":true,"schema":{"type":"string","format":"uuid"}},
                {"in":"query","name":"details","required":false,"schema":{"type":"boolean"}},
                {"in":"header","name":"x-token","required":true,"schema":{"type":"string"}},
                {"in":"cookie","name":"version","required":true,"schema":{"type":"integer"}}
            ],
            "requestBody":{"required":true,"content":{"application/json":{"schema":{"$ref":"#/components/schemas/Item"}}}},
            "responses":{
                "201":{"content":{"application/json":{"schema":{"$ref":"#/components/schemas/Item"}}},
                    "headers":{"X-version":{"schema":{"type":"integer"}},"Set-Cookie":{"schema":{"type":"string","const":"session=abc"}}}},
                "400":{"content":{"application/problem+json":{"schema":{"oneOf":[
                    {"type":"object","required":["reason"],"properties":{"reason":{"type":"integer"}}},
                    {"type":"object","required":["resource"],"properties":{"resource":{"type":"string"}}}
                ]}}}},
                "401":{"description":"Unauthorized"},
                "429":{"description":"Slow down"}
            }
        }}}
    })
}

impl Project {
    fn contract(&self, doc: &serde_json::Value, bucket: &str) -> serde_json::Value {
        self.write("api.json", &doc.to_string());
        let report = self.report(&["--openapi", "api.json"], i32::from(bucket == "failed"));
        assert_eq!(report["openapi"][bucket], 1, "{report}");
        report
    }
}

#[test]
fn openapi_matches_effective_auth_presence_composition_and_repeated_statuses() {
    use serde_json::json;
    let p = Project::new("contract");
    let doc = orders_contract(&p);
    p.contract(&doc, "checked");
    for (pointer, value, message) in [
        ("/security/0/Login", json!(["wrong"]), "scopes"),
        (
            "/paths/~1orders~1{id}/post/parameters/1/required",
            json!(true),
            "expected optional",
        ),
        (
            "/paths/~1orders~1{id}/post/parameters/2/required",
            json!(false),
            "expected required",
        ),
        (
            "/paths/~1orders~1{id}/post/requestBody/required",
            json!(false),
            "request body",
        ),
        (
            "/paths/~1orders~1{id}/post/parameters/0/schema/format",
            json!("date"),
            "format",
        ),
        (
            "/components/schemas/Base/properties/id/type",
            json!(["string", "null"]),
            "nullable",
        ),
        (
            "/components/schemas/Item/allOf/1/required",
            json!(["stage", "tenant"]),
            "unexpected required request body.tenant",
        ),
        (
            "/components/schemas/Item/allOf/1/required",
            json!([]),
            "expected required",
        ),
        (
            "/components/schemas/Item/allOf/1/properties/stage/enum",
            json!(["open"]),
            "enum variants",
        ),
        (
            "/paths/~1orders~1{id}/post/responses/201/headers",
            json!({}),
            "header X-Version",
        ),
        (
            "/paths/~1orders~1{id}/post/responses/201/content",
            json!({}),
            "missing response 201 body",
        ),
        (
            "/paths/~1orders~1{id}/post/responses/400/content/application~1problem+json/schema/oneOf/0/properties/reason/type",
            json!("boolean"),
            "response 400",
        ),
    ] {
        let mut bad = doc.clone();
        *bad.pointer_mut(pointer).unwrap_or_else(|| panic!("{pointer}")) = value;
        let report = p.contract(&bad, "failed");
        assert!(report["errors"].to_string().contains(message), "{pointer} {report}");
    }
    let mut bad = doc.clone();
    bad["paths"]["/orders/{id}"]["post"]["security"] = json!([]);
    p.contract(&bad, "failed");
    let mut bad = doc.clone();
    bad["paths"]["/orders/{id}"]["post"]["responses"]["409"] = json!({"description":"Conflict"});
    p.contract(&bad, "failed");
    let mut unsupported = doc;
    unsupported["components"]["schemas"]["Base"]["properties"]["id"] = json!({"type":"string"});
    p.contract(&unsupported, "unknown");
}

#[test]
fn openapi_matches_nullable_union_and_observes_no_content() {
    let p = Project::new("union");
    p.model(
        "api.rs",
        r#"
        union result "Result" {description "Lookup."; variant id: int; variant title: string;}
        endpoint find "Find" {description "Find."; http get "/items"; returns 200 result?;}
        endpoint erase "Erase" {description "Erase."; http delete "/items"; returns 204;}
    "#,
    );
    let mut doc = serde_json::json!({"openapi":"3.0.3","paths":{"/items":{
        "get":{"responses":{"2XX":{"content":{"application/json":{"schema":{"anyOf":[
            {"type":"integer","nullable":true},{"type":"string"}
        ]}}}}}},
        "delete":{"responses":{"204":{"description":"Gone"}}}
    }}});
    p.write("api.json", &doc.to_string());
    let valid = p.report(&["--openapi", "api.json"], 0);
    assert_eq!(valid["openapi"]["checked"], 2, "{valid}");
    doc["paths"]["/items"]["delete"]["responses"]["204"]["content"] =
        serde_json::json!({"application/json":{"schema":{"type":"integer"}}});
    doc["paths"]["/items"]["get"]["responses"]["2XX"]["content"]["application/json"]["schema"]["anyOf"][0]["nullable"] =
        false.into();
    p.write("api.json", &doc.to_string());
    let failed = p.report(&["--openapi", "api.json"], 1);
    assert_eq!(failed["openapi"]["failed"], 2, "{failed}");
}
