# Maybe and Empty

How many coins are in a chest you haven't opened? Zero would mean you
already know it's empty. Use `Maybe<Num>` to keep those cases apart.

```eira
mark coins: Maybe<Num>;
chant coins manifests; // false

coins = 0;
fate coins manifests {
    chant coins!; // 0
}

vanish coins;
chant coins manifests; // false
```

- A `Maybe<W>` mark with no initializer starts empty. Assign a `W` to fill it.
- `value manifests` asks whether a value is present and gives a `Truth`.
- `value!` extracts the inner value. Asserting an empty value stops the scroll.
- `vanish` clears the mark so you can fill it again later.

## Looking up a value

```eira
bind prices = vault { "torch": 3 };
bind cost = prices["rope"];
fate cost manifests {
    chant cost!;
} divert {
    chant "Ask the shopkeeper.";
}
```

A [vault](vaults.md) lookup gives a `Maybe<V>`. You must extract the
value before passing it to a spell expecting a plain `V`. Here the rope
is missing, so the scroll prints the fallback.

## Empty releases

A spell without a declared release weave defaults to `Empty`. It can
finish by reaching its closing brace or leave early with `release;`.
Use `Maybe<W>` when callers need to know whether a result was found.
