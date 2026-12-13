# In-Memory Account Ledger Core

Replays the fixture event stream and prints the end-of-day state for each account.

## Run

Replay the fixture stream, which is compiled into the library from `ledger-core/fixtures/scenario.txt`:

```sh
cargo run -p ledger-replay
```

Replay another stream written in the same format:

```sh
cargo run -p ledger-replay -- STREAM_FILE
```

Replace `STREAM_FILE` with the path to the file. The format is described at the top of `ledger-core/fixtures/scenario.txt`. Events are replayed in the order the file lists them.

## Read the report

The report has one block per day, then the interest and the fees to review.

For each day and account:

- `closing ledger balance`: the balance of that day as it stood when the day closed, counting entries with a value date on or before the day and booked on or before it.
- `as known at end`: the balance of the same day counting every entry booked in the window. `(restated by later entries)` marks a day that a back-dated entry changed after it closed.
- `available at close`: the closing ledger balance minus the holds still open at the close.
- `entries booked`: entries booked that day, with their value date.
- `fees assessed`: overdraft fees booked that day, each with the day it charges for.
- `authorizations`: every hold placed so far, either still held or with its settlement and the amount it released, then every authorization declined so far. A decline places no hold; its reason is under `errors` on the day it was declined.

Each day ends with `errors`: events that moved no money and why, and negative days in a currency with no overdraft fee. After Day 6 come each day's interest accrual and the capitalized total, then the overdraft fees whose day would no longer be negative without them. Those fees are flagged for review, not refunded.

## Measure at scale

```sh
cargo run --release --example scale -- AXIS FACTOR
```

Replace `AXIS` with `accounts` to multiply the number of accounts or `history` to multiply the events per account, and `FACTOR` with the multiplier. The base stream has 100 accounts with 10 events each. The example prints the event, posting, fee, hold and rejection counts, the replay and render times in milliseconds, and the size of the report in bytes.

## Check

```sh
cargo fmt --all --check
CARGO_BUILD_WARNINGS=deny cargo clippy --workspace --all-targets
cargo test --workspace
```

`ledger-core/tests/fixture_report.txt` is the full fixture report the tests expect, and `ledger-core/tests/acceptance.rs` has one test per acceptance criterion, refused or not (`REJECTED.md`). One test fails against this design on purpose and is ignored so the suite stays green. Its comments say what it reveals. Run it with:

```sh
cargo test -p ledger-core --test design_gap -- --ignored
```

## Layout

- `ledger-core`: parsing, replay and report rendering, with no I/O. The replay checks its invariants after every event and every close and stops with an error if one fails.
- `ledger-replay`: the binary that runs the replay and writes the report to stdout.

## Documents

- [NUMBERS.md](NUMBERS.md): every constant in the code and why it has that value.
- [AMBIGUITIES.md](AMBIGUITIES.md): where the spec allows more than one reading, which one this code takes, and the tests that pin it.
- [REJECTED.md](REJECTED.md): acceptance criteria this code does not follow and why, and approaches abandoned during the build.
- [ARCHITECTURE.md](ARCHITECTURE.md): scale, value-dated entries in production, the authorization lifecycle and what was cut. Build the PDF with `pandoc ARCHITECTURE.md -o ARCHITECTURE.pdf --pdf-engine=xelatex`.
- [WORKLOG.md](WORKLOG.md): what was done when.
