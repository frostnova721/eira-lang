# Compiler pipeline

Follow `chant 2 + 3;` from scroll to screen with the [CLI flags](cli.md).

| Stage | What happens | Inspect with |
| --- | --- | --- |
| Scanning | The scanner splits source into tokens such as `chant` and `+`. | `--ptkn` |
| Parsing | The parser builds a syntax tree with the addition inside the chant. | `--past` |
| Weave analysis | The analyser resolves names, checks scopes and verifies the operands. | `--pwast` |
| Code generation | The compiler lowers the woven tree to instructions and records constants and source locations. | `--pinst` |
| Assembly | The assembler encodes instructions as bytecode. | `--pbc` |

Constant folding can turn `2 + 3` into a single constant. Compare the
syntax tree with the instructions to see which work remains for the VM.

Unless you pass `--no-run`, the VM executes the bytecode and prints `5`.
