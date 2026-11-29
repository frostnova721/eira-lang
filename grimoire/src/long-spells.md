# Long Spells (Async)

Some magic takes time: a timer, a request, a slow ritual. A **long spell** runs on its
own, so the rest of the scroll does not have to stand still while it works.

## Declaring a long spell

Put `long` in front of `spell`. Everything else stays the same.

```eira
long spell nap(name: Text, ms: Num):: Text {
    bide slumber(ms);
    release name;
}
```

## Promises

Casting a long spell does not wait for it. It immediately gives back a
**Promise**, a value that will be fulfilled later. The spell above releases `Text`,
so casting it gives a `Promise<Text>`.

```eira
bind p: Promise<Text> = nap("cat", 100);
chant p; // Promise <pending>
```

## Biding

`bide` waits for a promise to be fulfilled and gives back its value.

```eira
bind name: Text = bide p;
```

While one long spell bides, the others keep running. These two naps happen at the
same time, so the scroll takes about 200 ms instead of 300 ms:

```eira
bind a = nap("a", 200);
bind b = nap("b", 100);
chant bide a;
chant bide b;
```

`bide` can be used at the top level of a scroll, or inside a long spell. Using it
inside an ordinary spell is a curse, so ordinary spells never pause halfway.

Long spells can also be attuned to signs: `long spell` works inside an `attune` block.

## How it runs

- Casting a long spell queues it as a new **task**. It starts once the current task bides
  or finishes, not straight away.
- When a task bides on a pending promise, it is put aside and the next ready task runs.
- When the promise is fulfilled, every task biding on it is woken up.
- The scroll ends once every task has finished.
- If tasks are left biding on promises that nothing will ever fulfil, Eira stops with an error
  instead of waiting forever.

## Native long spells

| Spell | Releases | What it does |
| --- | --- | --- |
| `slumber(ms: Num)` | `Promise<Empty>` | Waits for `ms` milliseconds. |

Native spells like `slumber` do their work on a separate thread. They send their
result back to the scroll, which fulfils the promise.
