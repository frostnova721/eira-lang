# Weaves

A **weave** is a type. It tells Eira what a value can do. The compiler
tracks these capabilities using [strands](strands.md).

| Weave | Meaning |
| --- | --- |
| `Num` | A floating-point number, such as `3` or `2.5` |
| `Text` | A string, such as `"ember"` |
| `Truth` | Either `true` or `false` |
| [Sign](signs.md) | A structure named in your scroll. Use its name, such as `Sword`, in annotations. |
| [`Spell<W>`](closures.md) | A spell that releases `W` |
| [`Deck<W>`](decks.md) | An ordered collection, optionally bounded as `Deck<W, N>` |
| [`Maybe<W>`](maybe.md) | A value of weave `W` that may be absent |
| [`Promise<W>`](long-spells.md) | A future result of weave `W` |
| [`Range`](control-flow.md) | An inclusive interval such as `1..3` |
| [`Vault<K, V>`](vaults.md) | A map from keys to values, optionally bounded as `Vault<K, V, N>` |
| `Empty` | Absence of a value |

Substitute actual weaves for `W`, `K` and `V`. For example, `Deck<Text, 3>`
holds up to three strings. `N` stands for a capacity.

Two more weaves are internal. `Module` represents an imported namespace.
`Cursed` marks an expression whose error has already been reported so
the analyser can avoid repeating it.

> A small insider info: These weaves used to have Weave at the end of their name, but was removed for convenience! It was like NumWeave, TextWeave...

You could say these are the foundation of the world's best type system! /s
