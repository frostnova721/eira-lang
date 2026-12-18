# Decks

A deck keeps values of one weave in order. The first card is at index `0`.

```eira
bind hand: Deck<Text> = ["sun", "moon"];
hand[0] = "star";
hand.push("tower");
chant hand[0];     // star
chant hand.size(); // 3
```

`bind` keeps the name attached to this deck. You can still change its cards.
Assigning the deck to another name shares it.

```eira
bind cards = [10, 20];
bind other = cards;
other[2] = 30;
chant cards[2]; // 30
```

Writing at the current length appends a card. Reading at that index before
the write would fail. Use whole, nonnegative indices and avoid gaps.

## A deck with a limit

```eira
bind belt: Deck<Text, 2> = ["potion"];
belt.push("key");
chant belt.size();     // 2
chant belt.max_size(); // 2
bind picked: Maybe<Text> = belt.pop();
fate picked manifests { chant picked!; }
```

The limit is a capacity. The belt starts with one item and has room for
one more. Adding a third before removing one causes a runtime error.

`pop()` removes the last card. On an empty deck it returns an empty
[Maybe](maybe.md). See the [deck methods](spells.md#deck-methods) for
ways to inspect a deck without removing cards.
