# Spell values and closures

Writing a spell's name on its own gives you the spell. Adding parentheses
casts it. In this scroll, the bell stays silent until the last line.

```eira
spell bell():: Text { release "Ding!"; }
bind alarm = bell;
chant alarm();
```

`Spell<Text>` describes a spell that releases `Text`. The weave names
the release type. The declaration gives the reagent list.

## Capturing a local

A nested spell can read a name from an enclosing scope. We call a spell
that carries its surroundings with it a **closure**.

```eira
spell tower() {
    bind bells = 3;
    spell ring() { chant bells; }
    cast ring;
}
cast tower;
```

`ring` reads `bells` without taking a reagent. Both names are local to
`tower`. There's a known limitation when returning a nested spell from a
spell with reagents. The returned spell can inherit the outer reagent list.

## Recursion

A spell can cast itself. Give it a stopping condition before the next cast.

```eira
spell factorial(n: Num):: Num {
    fate n <= 1 { release 1; }
    release n * factorial(n - 1);
}
chant factorial(5); // 120
```

Each cast waits for the next smaller factorial. At `1` the spell releases
immediately, and the waiting casts finish their multiplications.
