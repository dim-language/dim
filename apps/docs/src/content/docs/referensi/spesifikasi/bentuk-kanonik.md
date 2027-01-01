---
title: Canonical form
description: One text form for every dim model, including the order of block contents.
---

## 17. Canonical form

Every valid dim text has **one** canonical form. `dim fmt` produces it, and tools that write dim text (such as an editor that edits through the map) must write the parts they change in this form.

The formatter changes spaces, line breaks, indentation, and **the order of statements within blocks**. It never changes ids, names, prose, values, paths, or comments, so the parsed model is identical except for `spans`. Formatting text that's already canonical changes nothing.

The formatter only works on valid text. Text with errors isn't formatted.

### 17.1 Layout

1. **Files.** UTF-8 without a BOM, `\n` line breaks, ending in exactly one `\n`, with no trailing spaces outside literals and comments.
2. **Indentation.** Two spaces per block level, no tabs.
3. **One statement per line.** Start each statement on a new line.
4. **Nonempty blocks.** Put `{` one space after the head. Start the contents on the next line, indented one level deeper. Put `}` on its own line, aligned with the start of the line containing `{`.
5. **Long relations.** If the head including indentation and ` {` or `;` exceeds 80 characters, put `id:` on its own line. Indent the source and the `-> target` line one level. Move a label that does not fit to the next line at the same indentation. Indent the body one level past the arrow.
6. **Empty blocks** on elements and relations aren't written: `container db "Orders DB";` is only valid if the element has no required properties. `extend`, `flow`, `environment`, and flow branches always use a block.
7. **Spaces within a line.** Tokens are separated by one space, except: no spaces around `.`, after a leading `::`, before `;`, `,`, a member's `:`, and `[]`; no spaces inside `<` `>`; a relation id's `:` sticks to the id; one space after `,`.
8. **Blank lines.** One blank line is required between groups of statements ([§17.2](#172-order-within-blocks)), and around elements, relations, or `extend`s written with a multiline block. Elsewhere, blank lines written by the author are kept, at most one in a row. There are no blank lines at the start of a file, right after `{`, or right before `}`.
9. **Comments.** Their content isn't changed. A comment belongs to the statement below it and moves with it. A trailing comment stays on its line, separated by one space.
10. **Multiline prose.** The opening `"""` ends its property's line. Content lines and the closing `"""` are indented one level deeper than the property.
11. **`meta`.** Its content is written as JSON with two-space indentation, with keys in the order written.
12. **Long lines.** The target is 80 characters including indentation. Indent continuations one level. Strings, paths and comments stay intact even when longer. Window size does not affect the output.

### 17.2 Order within blocks

The formatter preserves the order of all top-level statements, including `import`, `extend`, `remove`, and declarations in `dim.config`. This order determines when targets become available and how styles apply.

Inside blocks, the formatter sorts only consecutive properties and members. Child elements, relations, `extend`, `unset`, `deploy`, `omit`, flow steps and branches stay in place. For example, `unset description` must stay ahead of its replacement value. Relations keep their order even across different nesting levels.

1. **Properties**, in a fixed order: `description`, `role`, the endpoint protocol line, `paradigm`, kind-specific properties (in the order of their table in each chapter), `tech`, `tags`, `external`, `source`, `verify`, `meta`.
2. **Members**, in the order of the tables in [§7.4](/referensi/spesifikasi/level-kode/#74-members) and [§10.3](/referensi/spesifikasi/endpoint/#103-http). Members of the same kind keep the order written, because the order of `param`s and `field`s is meaningful.

In a relation block, the order is `op`, `data` (in source order), `tech`, `description`, `tags`, `meta`. Runtime properties follow in source order.

### 17.3 Example

This example assumes `dim.config` declares the technologies `postgres` and `kotlin` and the tag `pci`.

Before:

```dim
dim "0.6";
system shop "Online Shop"{
  container db "Orders DB" { tags pci ; role database; tech postgres;}
  saveOrder:api.orders->db { data push string; op write; }
  container api "API" {
    tech kotlin;
    component orders "Orders" { description "Stores orders."; }
    role service;
  }
}
```

After:

```dim
dim "0.6";

system shop "Online Shop" {
  container db "Orders DB" {
    role database;
    tech postgres;
    tags pci;
  }

  saveOrder: api.orders -> db {
    op write;
    data push string;
  }

  container api "API" {
    tech kotlin;

    component orders "Orders" {
      description "Stores orders.";
    }

    role service;
  }
}
```

The formatter sorts the properties of `db` and `saveOrder`. The relation stays above `api`, and `role service` stays below `orders`.
