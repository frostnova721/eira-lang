# Ethereal spells

An **ethereal spell** has a declaration in Eira and an implementation
in the application hosting it. The declaration tells the compiler how
to check each cast.

```eira
ethereal spell double(n: Num):: Num;
ethereal spell fetch(url: Text):: Promise<Text>;

chant double(21);
bind page = fetch("example");
chant bide page;
```

Try this with [`--no-run`](cli.md). To execute it, a host must supply
both spells. Casting a spell without its provider causes a runtime error.

`double` returns a value directly. `fetch` returns a promise, so the
caller can [bide](long-spells.md) while the host finishes the work.
An Eira `long spell` has a body. An ethereal declaration ends with `;`
and uses `Promise<W>` as its release weave for deferred work.

## Boundary rules

- Declare ethereal spells at the top level, outside attunements.
- Cast them directly. They cannot be stored as spell values.
- Spell values cannot cross the host boundary. Promises are allowed
  only as the outer release weave.
- The compiler records imports for spells you cast. A declaration by
  itself requires no host implementation to run the rest of the scroll.
