# Rejected

## Acceptance criteria

To be filled in as each acceptance criterion is checked against the rules.

## Approaches abandoned during the build

### A balance folded over the whole journal

The first journal computed a balance by adding up every posting in the journal and keeping the ones on the account. It was the simplest correct version, and the tests passed on it. The scale example showed what it cost: each balance, fee check and reversal paid for the whole journal, so at 10,000 accounts and 100,000 events a replay took 87.6 s and the report 98.8 s, and ten times the accounts cost 67 to 94 times the replay time. The journal now keeps the positions of each account's postings and reads only that account. The replay went to 0.40 s and the report to 3.6 s at the same size, with the same report byte for byte (`WORKLOG.md`, 17:55 and 17:57).

### Holds and accruals found by scanning

After the journal index, the next measurements pointed at two more scans of the same kind. Every authorization, settlement and report line looked through every hold, and the interest section looked through every accrual for each account. Holds are now found by authorization id and listed per account, and the accruals are grouped once. At accounts ×100 the replay went from 408 ms to 107 ms and the report from 3,543 ms to 128 ms (`WORKLOG.md`, 23:35 and 23:36). The interest scan was found by taking it out as a probe and timing the report without it, before any change was made.

### A scale stream that lost money

The first version of the scale stream credited AED 5.00 where it now credits AED 1,900.00, so every ten-event cycle left the account worse off. Later authorizations were declined and their settlements then failed as unknown: history ×10 produced 1,800 rejections, so 18% of that run's events moved no money and the run did not measure the stream it was meant to. The credit now matches the back-dated debit and every run has 0 rejections (`WORKLOG.md`, 17:55, and `NUMBERS.md`).
