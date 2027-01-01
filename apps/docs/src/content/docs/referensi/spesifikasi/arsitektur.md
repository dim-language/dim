---
title: Reviewing architecture
description: Declare groups, views, rules and decisions, describe runtime behavior and configure lint checks.
---

Open the [working example](https://github.com/dim-language/dim/blob/main/apps/docs/examples/review/main.dim) or run these commands from the checkout.

```sh
dim check apps/docs/examples/review/main.dim
dim lint apps/docs/examples/review/main.dim --strict
dim dev apps/docs/examples/review/main.dim --view onboarding
```

## Rules and groups

The following declarations use the elements from the example. Each declaration has a camelCase ID unique within its kind. Put them at file scope, including in imported files. The compiler resolves element paths against the composed model. A removed element still named in a group or decision produces a diagnostic.

```dim
group frontend "Customer experience" { include buyer shop.web; }

rule noDirectDatabase {
  from role app;
  to role database;
  message "Use the service API.";
}

rule isolateOrders {
  from any;
  to shop.db;
  except shop.api;
  op write;
}

rule noCycles { acyclic container; }
```

A rule forbids matching relations. Both selectors accept a full path, `any`, `role <role>` or `group <id>`. A path includes descendants. Use `::any` for an element literally named `any`. A role matches the enclosing container. The optional `except` selector exempts **sources** and `op` narrows the operation. Selectors follow the initiator arrow, even when the data travels the other way.

An acyclic rule checks directed interaction cycles between containers after lifting both endpoints. It ignores structural links and edges internal to one container. The compiler rejects violations with E802 and reports the rule, offending relation or container, and message. These checks run in the SDK, `dim check` and the language server. To compare a proposed policy with a valid base, introduce it in the derived model.

## Views

```dim
view onboarding "Checkout overview" {
  focus group frontend;
  dependencies;
  depth container;
  hideExternal;
}
```

Use `focus` with a space-separated list of element paths or a single group. View members include the focus elements, their ancestors and their descendants. With `dependencies`, follow outgoing relations from the focus elements and their descendants for one hop. Include each target, its ancestors and its descendants. The optional `hideExternal` excludes external subtrees.

`depth` limits the kinds of elements shown. Choose `system`, `container`, `component` or `code` (the default). At `depth component`, the viewer opens parents until every selected component is visible, including nested components. Endpoints and code stay hidden. MCP lists the paths visible at this limit. The [HTML viewer](/referensi/baris-perintah/) lifts relations from hidden members to their visible ancestors at each level. Views guide presentation and do not enforce access control.

## Decisions

```dim
decision durableCheckout "Persist before publishing" {
  status accepted;
  date "2026-12-13";
  affects shop.api shop.db shop.events;
  context "A notification failure must not lose an order.";
  consequence "Consumers may receive a notification twice.";
}
```

Status accepts `proposed`, `accepted`, `rejected`, `deprecated` or `superseded`. Date is optional and uses YYYY-MM-DD. Select an affected element in an HTML map to read the decision. Filtered exports omit decisions when any affected element falls outside the selected graph. The MCP tool `dim_inspect` also accepts a decision ID.

## Runtime behavior

```dim
checkout: shop.web -> shop.api {
  op call;
  timeout 3s;
  retry 2;
  backoff exponential;
  idempotent;
}

notify: shop.api -> shop.events {
  op publish;
  delivery atLeastOnce;
  ordering perKey;
  retention 24h;
  deadLetter shop.failed;
}
```

These settings document intended behavior. Dim validates the declarations without executing requests or simulating failures. Durations in JSON use milliseconds. Backoff requires a positive retry count and accepts `fixed`, `linear` or `exponential`. A retry count excludes the initial attempt.

Publish and subscribe support `delivery` (`atMostOnce`, `atLeastOnce`, `exactlyOnce`), `ordering` (`unordered`, `fifo`, `perKey`), positive retention and a queue path for `deadLetter`. Only subscribe accepts `consumerGroup "name";`. Runtime settings on structural edges are invalid.

## Identity and quality checks

Use a path by default. Give a moving element a unique `meta { "stableId": "orders-api" }` before the move and keep it on both sides of the [comparison](/referensi/baris-perintah/). References inside a model still use paths.

Run `dim lint main.dim` for advisory checks. Use `--strict` to fail on any enabled warning. Each code can be set once per project in `dim.config`.

```dim
dim "0.6";
lint "W002" off;
lint "W004" error;
lint "W008" warn;
```

| Code | Check | Default |
|---|---|---|
| W001 | Component without relations, including descendants | warn |
| W002 | Service without an incoming interaction from outside its subtree | warn |
| W003 | Container in an interaction cycle | warn |
| W004 | Non-event endpoint without effective authentication | warn |
| W005 | Internal container without a local or inherited string in `meta.owner` | warn |
| W006 | Record, enum, union or alias without a resolved reference | warn |
| W007 | Flow without a person or external initiator in its steps | off |
| W008 | Code declaration without its own source location | off |

An `error` level fails `dim lint` even without `--strict`. `dim check` validates lint settings and architecture rules independently of lint findings.
