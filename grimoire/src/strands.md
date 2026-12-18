# Strands

A **strand** describes an operation a weave supports. For example,
`Num` supports addition and `Text` supports concatenation. Both use
`+`, but combining a number and text requires an explicit conversion.

The compiler combines flags from `src/compiler/types/strand.rs` in a
64-bit mask. Each flag represents one capability.

| Strand | Capability |
| --- | --- |
| `ADDITIVE`, `SUBTRACTIVE` | Addition and subtraction |
| `MULTIPLICATIVE`, `DIVISIVE` | Multiplication and division |
| `ORDINAL`, `EQUATABLE` | Ordering and equality tests |
| `CONDITIONAL` | Conditions and logical negation |
| `CONCATINABLE` | Concatenation |
| `INDEXIVE`, `ITERABLE` | Indexing and iteration |
| `CALLABLE` | Casting a spell |
| `MAYBE` | Checking for presence |

`NO_STRAND` is the zero mask. Strands guide the compiler. In a scroll,
write the [weave](weaves.md) you need in the annotation.
