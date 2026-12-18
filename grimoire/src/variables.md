# Variables and scope

A variable gives a value a name. Eira infers the weave from the initial
value unless you write it explicitly, as in `mark stamina: Num = 10;`.

## Marks

Use `mark` when you plan to assign a new value to the name.

```eira
mark stamina = 10;
stamina = 5;
chant stamina; // 5
```

Assigning `"Exhausted"` to `stamina` would cause a compile error.
Once Eira infers `Num`, later assignments must still fit that weave.

## Binds

```eira
bind coffee_monster = "I love coffee!";
chant coffee_monster;
```

You can't reassign `coffee_monster`, even to another `Text`. The monster
has made up its mind. A bound [deck](decks.md) or [vault](vaults.md)
can still change its contents.

## Scope

```eira
mark coins = 8;
fate coins >= 5 {
    bind fare = 5;
    coins = coins - fare;
}
chant coins; // 3
```

The block can use the outer `coins`. The name `fare` belongs only to
the block. A nested spell can also [capture](closures.md) an outer name.
