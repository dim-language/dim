use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Stdio};

fn exchange(lines: &[Value]) -> Vec<Value> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_dim-mcp"))
        .arg("../../packages/sdk-typescript/test/fixtures/shop/main.dim")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    for line in lines {
        writeln!(stdin, "{line}").unwrap();
    }
    drop(stdin);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect()
}

fn call(name: &str, args: Value) -> Value {
    json!({"jsonrpc":"2.0","id":name,"method":"tools/call","params":{"name":name,"arguments":args}})
}

#[test]
fn handshake_and_validation() {
    let replies = exchange(&[
        json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}),
        call("dim_path", json!({"to":"shop.db"})),
        call("dim_search", json!({"path":"other.dim"})),
        call("dim_inspect", json!({"id":"missing"})),
        json!({"jsonrpc":"2.0","id":2,"method":"ping"}),
    ]);
    assert_eq!(replies.len(), 6);
    assert_eq!(replies[0]["result"]["protocolVersion"], "2025-06-18");
    let tools = replies[1]["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 8);
    assert!(tools.iter().all(|t| t["annotations"]["readOnlyHint"] == true));
    assert_eq!(replies[2]["error"]["code"], -32602);
    assert_eq!(replies[3]["error"]["code"], -32602);
    assert_eq!(replies[4]["result"]["isError"], true);
    assert_eq!(replies[5]["result"], json!({}));
}

#[test]
fn shop_graph() {
    let replies = exchange(&[
        call("dim_search", json!({"query":"POSTGRES"})),
        call("dim_writers", json!({"id":"shop.db"})),
        call("dim_callers", json!({"id":"shop.api.checkout.post"})),
        call("dim_dependencies", json!({"id":"shop.reports"})),
        call("dim_impact", json!({"id":"shop.db"})),
        call("dim_path", json!({"from":"customer","to":"shop.db"})),
        call("dim_path", json!({"from":"shop.db","to":"customer"})),
        call("dim_flows", json!({"id":"insertOrder"})),
        call("dim_inspect", json!({"id":"checkout"})),
        call("dim_impact", json!({"id":"shop.api.checkout.service.total"})),
    ]);
    let data: Vec<_> = replies
        .iter()
        .map(|r| {
            let result = &r["result"];
            assert!(result["structuredContent"].is_object(), "{r}");
            assert_eq!(
                serde_json::from_str::<Value>(result["content"][0]["text"].as_str().unwrap()).unwrap(),
                result["structuredContent"]
            );
            &result["structuredContent"]
        })
        .collect();
    assert_eq!(data[0]["elements"][0]["id"], "shop.db");
    assert_eq!(data[1]["edges"].as_array().unwrap().len(), 2);
    assert_eq!(data[2]["edges"][0]["relation"], "postCheckout");
    assert_eq!(data[3]["edges"][0]["op"], "read");
    assert!(
        data[4]["dependents"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["id"] == "customer" && d["depth"] == 4)
    );
    assert_eq!(data[5]["path"][2]["op"], "handler");
    assert_eq!(data[6]["found"], false);
    assert_eq!(data[7]["flows"][0]["id"], "checkout");
    assert_eq!(data[8]["matches"][0]["span"]["file"], "main.dim");
    assert!(
        data[9]["dependents"]
            .as_array()
            .unwrap()
            .iter()
            .all(|d| d["id"] != "shop.api.checkout.service.total")
    );
}
