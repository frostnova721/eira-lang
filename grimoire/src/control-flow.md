# Control flow

## Choosing a path

`fate` takes a `Truth`. When the condition is true, Eira runs the first
block. An optional `divert` block handles the other path.

```eira
bind coins = 7;
fate coins >= 5 {
    chant "The ferryman waves you aboard.";
} divert {
    chant "You'll have to swim.";
}
```

## Repeating a ritual

`while` checks its condition before each pass. Use `flow` to skip the
rest of the current pass and `sever` to leave the loop.

```eira
mark floor = 0;
while floor < 7 {
    floor = floor + 1;
    fate floor == 2 { flow; }   // The library is closed.
    fate floor == 5 { sever; }  // The stairs end here.
    chant floor;
}
```

You'll visit floors `1`, `3` and `4`. Advance the counter before `flow`
or you might spend eternity outside the library.

## Cycles and ranges

A cycle binds the name before `~~` to each value in turn.

```eira
bind runes = ["ash", "oak", "yew"];
rune ~~ runes {
    chant rune;
}

step ~~ 1..3 {
    chant step;
}
```

This chants the three runes in [deck](decks.md) order, then `1`, `2`,
`3`. A range includes both ends. `3..3` runs once and `3..1` runs zero
times. An empty deck also skips the body.

To visit a [vault](vaults.md), cycle over `inventory.keys()`. Key order
is unspecified.
