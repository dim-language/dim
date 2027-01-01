# Interactive maps

Run these commands from the folder containing the entry file and its `dim.config`.

```sh
dim render main.dim
dim render main.dim --view summary -o overview.html
dim render main.dim --output - > architecture.html
dim render main.dim --environment production -o production.html
dim dev main.dim --environment production
dim dev main.dim --port 7878
dim dev main.dim --view summary --port 0
```

`render` writes a sibling HTML file by default. Use `-o` or `--output` to choose a different HTML file, or `-` to write to stdout. Open the export directly in a browser with JavaScript enabled. The map, styles and controls are embedded and work offline. The export includes the displayed model descriptions and flow details, so review them before sharing.

Choose a detail level to move from systems to code. Drag the map to pan, use the wheel or zoom buttons to scale it, and select **Fit** to recenter. Select a box to inspect its path and description. Select a relation to highlight its arrow, or choose a flow to follow its numbered steps.

Both commands accept a named view declared in the model. For example, given a person named `buyer`, this view includes the buyer and their outgoing dependencies at system level.

```dim
view summary "Summary" {
  focus buyer;
  dependencies;
  depth system;
}
```

The depth sets the most detailed level available. Relations between deeper elements are lifted to visible ancestors. A flow appears only if the view includes every relation used by that flow.

## Deployment maps

Choose `--environment <id>` for one environment. It cannot be combined with `--view`. The map opens at full detail. Use the level menu to close nested nodes, then select a route to highlight its arrow. Each placement shows the container and replica count. The route list retains source relation IDs, with `infra:` on infrastructure relations. Absolute IDs such as `::customer` identify software outside the nodes. Omitted containers appear without arrows. Flow playback is available on software maps only.

Arrowheads mark the interaction target. Small boxed chevrons show data direction where space allows. The relation list also describes data with **send** and **receive**.

## Live preview

`dev` serves the map on `127.0.0.1` only. Open the URL printed to stderr. The default port is 7878, and port 0 chooses an available port. The open page polls for changes every 750 ms, including imports, amendments and configuration. Compilation errors appear in the page and clear after a successful edit. Stop the server with Ctrl+C.
