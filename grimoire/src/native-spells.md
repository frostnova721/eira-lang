# Native spell internals

The [native spell reference](spells.md#native-spells) covers the Eira
side. To follow a cast through Rust, start with `parseNum("42")`.

1. In `src/values/native_spells/mod.rs`, `find_standalone_spell`
   looks up `parseNum` in `STANDALONE_SPELLS`.
2. The `spell_info` function describes the reagents and release weave.
   For `parseNum`, the compiler expects `Text` and the caller receives `Num`.
3. At runtime the handler in `math.rs` reads the argument and attempts
   the conversion. Invalid numeric text can still fail here.

Methods also need a receiver. `find_method` chooses a table by receiver
weave before looking up the method name. That lets `size()` mean a
character count on text and an element count on a deck.

When adding a native method, check that the handler returns the weave
advertised by its metadata. Exercise both a valid call and a rejected
call in `tests/native_spells_test.rs`.
