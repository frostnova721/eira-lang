# Your first scroll

Welcome, mage! An Eira program lives in a **scroll**, a plain text file ending
in `.eira`. You'll write a spell that counts the embers left in a lantern.

## Build Eira

You'll need Rust with support for the 2024 edition and Cargo. From the Eira
repository, build the interpreter and try the bundled factorial scroll.

```sh
cargo build --locked
cargo run --locked -- eira_scripts/factorial.eira
```

If the last line says `120`, you're ready. Save this as `lantern.eira` in
the repository root.

```eira
// Each step through the cave costs one ember.
spell light(embers: Num) {
    chant "Embers left: @(embers.to_text())";
}

mark fuel = 3;
while fuel > 0 {
    cast light with fuel;
    fuel = fuel - 1;
}
chant "Darkness!";
```

```sh
cargo run --locked -- ./lantern.eira
```

```text
Embers left: 3
Embers left: 2
Embers left: 1
Darkness!
```

`spell` names a reusable action. Its **reagent** `embers` has the **weave**
(type) `Num`. Each `cast` runs the spell with the current fuel level.
`chant` prints a line, and `to_text()` converts the number to text.

Try changing `3` to `0`. The loop checks the fuel before the first step,
so you'll go straight to darkness.

If Eira asks for a project configuration, pass the path to the scroll.
Running without one uses a [project entry point](projects.md). See the
[CLI reference](cli.md) for checking a scroll without running it.
