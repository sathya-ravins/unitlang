# 3. Pratt parser for expressions, statement-level error recovery

Date: 2026-12-16

## Status

Accepted

## Context

The parser has to handle thirteen binary operators across six precedence levels, a
right-associative `^`, prefix `-` and `!`, and a second small grammar for units inside
brackets. The playground will show errors as the user types, so stopping at the first
error would hide the rest.

## Decision

- Expressions use a Pratt parser. Precedence and associativity sit in one table of
  binding powers (`infix_binding_power` in `parser.rs`); `^` is right-associative and
  binds tighter than prefix minus, so `-x^2` is `-(x^2)`.
- All six comparison operators share one level and cannot be chained: `a < b < c` is an
  error with a note suggesting `&&`, rather than silently comparing a boolean with `c`.
- Unit expressions (`[kg*m/s^2]`) have their own three small functions: products and
  quotients at one level, integer powers above them. Powers are limited to whole numbers
  up to 127; `1` is the only number allowed as a unit, for `[1/s]`.
- After a statement fails, the parser skips to the next `;`, a `}` that closes the
  current block, or a statement keyword, skipping any `{ ... }` it meets whole, then
  carries on. Every error is collected.
- A missing `;` is reported at the end of the previous token, not at the next one.

## Consequences

- Adding an operator means one line in the table and one in `infix_op`.
- Calls are only allowed on names (`f(x)`), since functions are not values.
