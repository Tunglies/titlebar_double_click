# titlebar-double-click

Standalone Tao test app for macOS titlebar double-click, maximize/restore, and resize/redraw timing.

Run from this directory:

```sh
cargo run
```

Trace resize/redraw/present timings:

```sh
TAO_TITLEBAR_DEMO_TRACE=1 cargo run
```

Run an automatic maximize/restore/exit cycle:

```sh
TAO_TITLEBAR_DEMO_TRACE=1 TAO_TITLEBAR_DEMO_AUTO=1 cargo run
```
