# Worklog

Times are local, UTC+5.

## 2026-12-11

- 21:16: Cargo workspace scaffolded: two crates, lint table, pinned toolchain, empty documents. No ledger logic yet.
- 22:13: Money type: AED and BHD precision, strict parsing, checked arithmetic that refuses to mix currencies. No rounding or splitting yet, those wait for the policy decisions.
- 22:14: Day window and typed ids for accounts, events and authorizations.
- 22:16: Scenario model and a parser for `fixtures/scenario.txt`. The fixture holds the two accounts and E1-E10 in stream order. A test pins every parsed event to the spec, and five deliberate code mutations each failed the test that targets them.

## 2026-12-12

- 17:26: Policy readings recorded in `AMBIGUITIES.md`: replay order, the two time axes, when fees are assessed and reassessed, fees after a reversal, the unknown and partial settlements, instalment split, interest rounding and base, the Day 6 close order, and a fee on the BHD account. Test names follow as the tests land.
- 17:29: Policy module: the AED overdraft fee, the daily accrual rounded half-even, and the split of an amount into parts with the extra minor units first. Property tests check that the parts always sum to the total and that an accrual is never more than half a minor unit off. Five code mutations each failed their targeted test.
- 17:31: Journal: append-only postings that refuse an unknown account or a foreign currency, and a balance on two axes, by value date and by what was booked as of a given day. Five code mutations each failed their targeted test.
- 17:38: Holds and the replay engine: events in stream order, a close for every day that reassesses fees oldest first, rejections kept outside the journal, reversals that compensate every posting of the target, and capitalization from each day's final balance. 22 engine tests and 3 hold tests on small scenarios with hand-worked numbers; 13 code mutations each failed the test for their rule. One mutation first survived the review-flag test, so the test now covers a day that stays negative only because of its own fee. Found while doing it: a fee caused only by an earlier flagged fee is not flagged itself, noted in `AMBIGUITIES.md`.
- 17:43: Daily report and the `ledger-replay` binary. Per day and account: closing ledger balance, the balance as known at the end with a mark when later entries restated it, available balance, entries booked, fees assessed, authorization states, then the day's errors; after Day 6 the accruals, the capitalization and the fees to review. A test pins the whole report for a small hand-worked scenario. Two tests on the fixture stream: replaying twice gives the same report, and so does sorting the stream by booked day. That last test fails when E10 is changed to a late BHD debit, so it can detect an order effect. Six report mutations: one survived at first (authorizations shown before the day they were placed), and a test now covers it.
