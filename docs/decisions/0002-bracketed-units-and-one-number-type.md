# 2. Units in brackets after a number, and one number type

Date: 2026-12-16

## Status

Accepted

## Context

A quantity needs a value and a unit. The obvious syntax, `3 m`, is ambiguous: in
`d / t s` the reader cannot tell where the expression ends and the unit begins, and
`m` could be a variable. F# uses angle brackets (`3.0<m>`), which clash with `<` and
`>` as comparison operators.

The language also needs a story for integers versus floats.

## Decision

- A unit is written in square brackets directly after a number: `9.81[m/s^2]`,
  `20[m/s]`. Inside the brackets the parser reads a unit expression built from
  identifiers, `*`, `/`, `^` and integer powers. Type annotations use the same form
  (`speed: [m/s]`), and `[]` means dimensionless.
- There is one numeric type, a 64-bit float. The unit carries the distinctions that
  separate types carry in other languages.
- The feature list is frozen at: `let`, `fn`, `unit` (declare a new base unit), `if`,
  `else`, `while`, `return`, booleans, strings for printing, and the arithmetic and
  comparison operators. No arrays, closures, modules or unit prefixes.

## Consequences

- The lexer stays context-free: units and variables are both `Ident` tokens and the
  parser decides by position.
- Square brackets are not available for indexing. That is fine while there are no arrays.
- Integer-only operations (array indices, bit operations) are out of scope.
- `1[km]` is a separate base unit unless declared otherwise; conversions are left out
  to keep the checker small.
