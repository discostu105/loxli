# D160: One command line, `loxli logic`

Status: accepted (2026-12-24)

## Context

The crate installed its own program, `loxl`. `loxli logic` ran the same code. Two programs one letter apart did the same
thing, the docs used both spellings, and the two could be different versions on one machine.

## Decision

- **`loxli logic <command>` is the only command line.** The published crate is a library without a program.
- **Every text says `loxli logic`**: help, errors, hints and docs. The names are literal in the source. Nothing rewrites
  them when they are printed.
- **The language keeps its name.** It is Lox Logic, its files end in `.loxl`, and the VS Code language id and settings
  stay `loxl`.
- **The crate's tests run a program of their own**, `loxli-logic` (`tests/bin/`). It needs the feature `_test-cli`, and
  only the crate's dev-dependency on itself turns that on. Cargo builds it with the tests, so it is never older than the
  code. `cargo build` and `cargo install` skip it, and the published crate leaves it out.

## Alternatives

- **Keeping `loxl` as an alias that prints a hint.** There would still be two programs to install and update.
- **Testing through the `loxli` binary.** Cargo gives a crate's tests only the crate's own programs, so
  `cargo test -p loxone-config` would need a separate build first, or run an old binary.
- **An example as the test program.** `cargo test --test <name>` does not build examples.
- **Calling the command line inside the test process.** The tests need a working directory each and read what is printed.

## Evidence

`tests/`: every command-line test runs `loxli-logic`. `cargo publish --dry-run` packages no program.
