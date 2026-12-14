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

Dim compares compiled elements, relations, flows, environments, deployments and configuration by ID or style selector. It ignores comments, source spans and the declaration order of those records. Fields containing lists retain their order, including flow steps. Changes to resolved references appear on the records that use them.

## Tracking moves

Give an element the same unique, nonempty string in both versions to track a rename or move.

```dim
person customer "Customer" {
  meta { "stableId": "shopper-1" }
}
```

Dim pairs matching stable IDs first, then matches remaining elements by full path. Without a shared stable ID, changing a path generally appears as a removal and an addition. Duplicate stable IDs in one model cause an error. The compiler rejects empty, padded or non-string values.
