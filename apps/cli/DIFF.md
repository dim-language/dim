# Comparing Dim models

Compare two entry files, each with its own adjacent `dim.config` and dependencies.

```sh
dim diff before/main.dim after/main.dim
```

Compare the working tree with the same path at a Git revision.

```sh
dim diff --base HEAD main.dim
dim diff --base origin/main diagrams/main.dim
```

The Git form resolves the revision once, then reads the entry file, configuration, imports and amended files from that commit. It leaves the checkout and index untouched. The working side includes uncommitted changes on disk.

Both sides must compile. A successful comparison exits with zero, including when changes are found. Errors go to stderr and return a nonzero status.

## Reading the report

```text
> element buyer -> customer
~ element customer.name: "Buyer" -> "Customer"
+ element shop.cart
- relation oldCheckout
```

The report marks moves with `>`, changed fields with `~`, additions with `+` and removals with `-`. An unchanged model prints `No semantic changes.`

Dim compares compiled elements, relations, flows, environments, deployments and configuration by ID or style selector. It ignores comments, source spans and most declaration order. Fields containing lists retain their order, including flow steps. Changes to resolved references appear on the records that use them.

Tag declaration order determines which style wins when an element has several tags. The report compares the order of tags that set the same property in both versions, even if no element currently uses them together. For example, `~ tag order.background: ["alpha","beta"] -> ["beta","alpha"]` means `alpha` now takes precedence over `beta` for backgrounds. Icons are compared separately. Adding or removing a tag alone does not produce an order change.

## Tracking moves

Give an element the same unique, nonempty string in both versions to track a rename or move.

```dim
person customer "Customer" {
  meta { "stableId": "shopper-1" }
}
```

Dim pairs matching stable IDs first, then matches remaining elements by full path. Without a shared stable ID, changing a path generally appears as a removal and an addition. Duplicate stable IDs in one model cause an error. The compiler rejects empty, padded or non-string values.

## CI reports

Use `--json` with either comparison form. A completed analysis writes one JSON object to stdout. Version 1 has `schemaVersion: 1`, `command: "diff"`, the entry paths `before` and `after`, the requested Git ref in `base` (otherwise `null`), and the arrays `changes` and `diagnostics`. Consumers should tolerate new fields.

| Change | Fields |
| --- | --- |
| `added` | `entity`, `id`, `afterLocation` |
| `removed` | `entity`, `id`, `beforeLocation` |
| `moved` | `entity`, destination `id`, `previousId`, both locations |
| `field` | `entity`, `id`, `field`, both locations, and `before` and `after` when present |

Read `kind` to select the row. A missing field value is omitted. A location is `null` when the compiler has no corresponding span. Otherwise it contains `file`, `line`, `col`, `endLine` and `endCol`. Files are relative to each side’s entry folder. Lines and character columns start at 1 and the end is exclusive. A deployment or infra relation ID includes the environment, for example `production/aws.gateway`.

A successful comparison returns 0. A compiler failure returns 2, sets `failedSide` to `before` or `after`, and fills `diagnostics` with the compiler code, message, severity and location. An empty change list alone cannot distinguish that result from an unchanged model. Invalid arguments, unreadable entries and Git failures return 2 with an error on stderr and no JSON report.

Run this example from a checkout with the base ref available, Dim on PATH and `jq` installed. The shell preserves the exit code of each command. The final check rejects a change that removes any software relation.

```sh
set -e
dim check main.dim --json > check.json
dim lint main.dim --strict --json > lint.json
dim diff --base origin/main main.dim --json > diff.json
jq -e '.schemaVersion == 1 and .command == "diff" and .diagnostics == [] and all(.changes[]; .kind != "removed" or .entity != "relation")' diff.json
```

For lint, read `findings` for `code`, `id`, `severity`, `message`, `location` and `cycle`. One W003 finding per cyclic component carries an example path with the starting container repeated at the end. Other findings have an empty `cycle`. The compiler reports E802 with the rule’s `location` and `ruleId` alongside the offending `relationId` and `relationLocation`. Strict mode changes the exit code while preserving the configured severity.
