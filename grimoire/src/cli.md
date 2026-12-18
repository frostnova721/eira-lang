# CLI and troubleshooting

From a checkout, use `cargo run --locked --` in place of `eira` in
the commands below. Cargo's `--` passes the remaining arguments to Eira.

```sh
eira ./lantern.eira
eira ./lantern.eira --no-run
eira ./lantern.eira --no-run --pinst
```

With no path, Eira looks for a [project entry](projects.md).

| Option | Effect |
| --- | --- |
| `--no-run` | Compile and stop before starting the VM |
| `--no-warn` | Suppress warnings |
| `--ptkn` | Print scanner tokens |
| `--past` or `--past=N` | Print the syntax tree with optional numeric verbosity |
| `--pwast` or `--pwast=N` | Print the woven tree with optional numeric verbosity |
| `--pinst` | Print instructions |
| `--pbc` | Print bytecode |

The CLI currently ignores unknown long options. Check spelling, especially
when using `--no-run`. Some failures print diagnostics and still return
a successful process status.

## Curses and omens

A **curse** stops compilation. An **omen** warns about code that can
still compile. Start with the first reported file, line and column.
For a missing delimiter, also check the preceding line.

Try changing `mark fuel = 3;` in [your first scroll](getting-started.md)
to `mark fuel: Num = "3";`. Run with `--no-run`. The quotes give the
literal the weave `Text`. Remove them to satisfy `Num`.

Runtime errors happen after compilation. For example, `parseNum("ash")`
passes the weave check because its reagent is text, but conversion fails
when the VM runs it. Read the trace from the failing spell outward to
its callers. Check the input at each call site.
