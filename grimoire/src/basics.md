# Expressions and text

A scroll runs from top to bottom. End a statement with `;` and group
statements inside braces. A line comment starts with `//`.

```eira
bind name = "Rowan";
bind cost = 2 + 3 * 4;
chant "Welcome, @name!";
bind total = 2 * cost;
chant "Two potions cost @(total.to_text()) coins.";
chant cost <= 15;
```

This prints `Welcome, Rowan!`, `Two potions cost 28 coins.` and `true`.
Use `@name` for one name and `@(expression)` for a calculation inside
double quotes. Interpolate `Text`, converting numbers with `to_text()`.
Joining two pieces of text with `+` also works.

## Operators

| Write | Meaning |
| --- | --- |
| `-n`, `!ready` | Negate a number or invert a truth value |
| `*`, `/`, `%` | Multiply, divide, take the remainder |
| `+`, `-` | Add or subtract numbers |
| `<`, `<=`, `>`, `>=` | Compare numbers |
| `==`, `!=` | Test equality or inequality |
| `=` | Assign a value |

Multiplication, division and remainder bind more tightly than addition
and subtraction. Try `(2 + 3) * 4` in the scroll above to make the cost
`20`. Use `==` when asking a question in a [branch](control-flow.md).

## Talk to the mage

```eira
bind visitor = ask("Who goes there? ");
chant "Enter, @visitor.";
```

`ask` prints a prompt and reads a line of `Text`. Use `listen()` to
read without a prompt. If you need a number, check the rules for
[parseNum](spells.md#parsenum-text-to-num) first. Invalid input stops the scroll.
