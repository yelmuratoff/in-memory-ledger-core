# In-Memory Account Ledger Core

Replays the fixture event stream and prints the end-of-day state for each account.

## Run

```sh
cargo run -p ledger-replay
```

## Check

```sh
cargo fmt --all --check
CARGO_BUILD_WARNINGS=deny cargo clippy --workspace --all-targets
cargo test --workspace
```

## Layout

- `ledger-core`: parsing, replay and report rendering, with no I/O.
- `ledger-replay`: the binary that runs the replay and writes the report to stdout.

## Documents

- [NUMBERS.md](NUMBERS.md): every figure in the output and how it was derived.
- [AMBIGUITIES.md](AMBIGUITIES.md): where the spec allows more than one reading, and which one this code takes.
- [REJECTED.md](REJECTED.md): acceptance criteria this code does not follow, and why.
- [WORKLOG.md](WORKLOG.md): what was done when.
