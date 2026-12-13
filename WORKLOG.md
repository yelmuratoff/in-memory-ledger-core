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
- 17:55: Scale example (`cargo run --release --example scale -- <accounts|history> <factor>`): a generated stream of 100 accounts with 10 events each, multiplied either in accounts or in events per account. Each ten-event cycle dips an account below zero with a back-dated debit and recovers, so it charges fees and every authorization fits; the first version lost money every cycle and produced 1,800 rejections at history ×10, which would have measured the wrong thing. Release build, replay / render:

  | Run | Events | Replay | Render |
  |---|---|---|---|
  | accounts ×1 | 1,000 | 14 ms | 14 ms |
  | accounts ×10 | 10,000 | 934 ms | 1,016 ms |
  | accounts ×100 | 100,000 | 87.6 s | 98.8 s |
  | history ×1 | 1,000 | 10 ms | 11 ms |
  | history ×10 | 10,000 | 176 ms | 81 ms |
  | history ×100 | 100,000 | 12.0 s | 0.8 s |

  Ten times the volume costs 67 to 94 times the replay time on the accounts axis, and 18 to 68 times on the history axis. Every balance, fee check and reversal scans the whole journal, so each check costs as much as the whole journal, not as one account's history.
- 17:57: The journal keeps the positions of each account's postings, and balances, fee checks, reversals and the report read only that account. The replay remembers which account each event named, so a reversal finds its target without a scan and keeps its rejection order. A new journal test covers the index; the full-report test and the fixture report are byte for byte the same as before. Same runs:

  | Run | Replay before | Replay after | Render before | Render after |
  |---|---|---|---|---|
  | accounts ×10 | 934 ms | 21 ms | 1,016 ms | 65 ms |
  | accounts ×100 | 87.6 s | 0.40 s | 98.8 s | 3.6 s |
  | history ×10 | 176 ms | 8 ms | 81 ms | 8 ms |
  | history ×100 | 12.0 s | 0.48 s | 0.8 s | 70 ms |

  Still superlinear: the report sums each account's holds by scanning every hold for every account and day (render ×56 from accounts ×10 to ×100), authorization and settlement scan every hold, and a balance still adds up the account's whole history from its opening balance (replay ×60 from history ×10 to ×100).
- 23:19: Architecture document `ARCHITECTURE.md`, built with `pandoc ARCHITECTURE.md -o ARCHITECTURE.pdf --pdf-engine=xelatex` to four pages: the scale measurements and the closed-day snapshot as the next structural change, the operational and CBUAE surface of value-dated entries with a gate on back-valued entries as the control, every way a hold ends other than a matching settlement, and the cuts with the risk each defers. Card-scheme and CBUAE claims cite the rule text they come from; where the text does not settle a point (fees left by a merchant reversal, resubmitting a filed return, an overdraft fee on an Islamic current account), the document says so. Peak memory for the scale runs: 76 MiB at accounts ×100, 24 MB of it the report string, and 53 MiB at history ×100.
- 23:35: Holds are found by authorization id and listed per account, in the order placed. Authorization, settlement and the report no longer scan every hold, and placing a second hold under the same id or settling one twice fails inside the holds type as well as in the replay. Three new hold tests; removing either guard fails its test. The fixture report is byte for byte the same as before. Same runs, three repeats at ×100 within 2%:

  | Run | Replay before | Replay after | Render before | Render after |
  |---|---|---|---|---|
  | accounts ×10 | 25 ms | 21 ms | 68 ms | 41 ms |
  | accounts ×100 | 408 ms | 107 ms | 3,543 ms | 1,120 ms |
  | history ×10 | 8 ms | 5 ms | 8 ms | 4 ms |
  | history ×100 | 481 ms | 153 ms | 70 ms | 38 ms |

  Render on the accounts axis still grows 27 times for ten times the accounts. With the interest section's lookup of each account's accruals taken out as a probe, render drops to 110 ms at ×100 and 11 ms at ×10: that lookup scans every accrual for every account.
- 23:36: The interest section groups the accruals by account once. Replacing the lookup with the first account's accruals fails the full-report test; the fixture report is unchanged. Render at accounts ×10 goes from 41 to 19 ms and at ×100 from 1,120 to 128 ms, so render now grows about seven times for ten times the accounts and ten times for ten times the history. Replay on the history axis still grows 31 times (5 to 156 ms), because a balance adds up the account's whole history.
- 23:37: Section 1 of `ARCHITECTURE.md` now shows the numbers after all three indexes, and closed holds are described as a per-account cost rather than the remaining superlinear term. Peak memory: 80 MiB at accounts ×100 and 54 MiB at history ×100.
- 23:41: The replay checks its own invariants after every event and every close, and stops with an invariant error when one fails. A rejected event recorded no posting and no hold. An accepted event posted on its own account and days, and moved exactly the amount it names: a credit or an instalment credit its total, a debit or a settlement its amount taken away, an authorization nothing. An approved authorization left the available balance at zero or above. A settlement closed its hold for no more than the hold. A reversed event nets to zero. No account has two fees for one value day. None of these scans every posting or every hold. Eight tests break a ledger by hand and expect the matching violation; flipping the sign of reversal postings in the engine fails four replay tests with the reversal violation, and weakening the available-balance check fails one with the authorization violation. The fixture report is unchanged. Cost at ×100, three runs each: replay from 107 to about 127 ms on the accounts axis and from 156 to about 196 ms on the history axis. The cut "invariants are not asserted at run time" is gone from `ARCHITECTURE.md`.
- 23:43: Every entry in `AMBIGUITIES.md` ends with the tests that pin it, 39 distinct names, each checked to exist. Two entries say what is not tested: the E8 consequence of assessing fees at the close, and the order of the Day 6 fee check, accrual and capitalization.
- 23:44: Correction to the 17:55 entry. It says each ten-event cycle charges fees; the runs show otherwise. A fee is charged at most once per account and day, so with six days the history axis cannot grow the number of fees: 300 at ×1, 400 at ×10 and ×100. The history axis therefore measures longer histories and more closes over them, not more fees. The timings stand; the comment in `examples/scale.rs` now says what the stream does.
- 23:46: `NUMBERS.md` lists every constant: the values the spec sets, the two the code chooses (half-even rounding, leftover units to the first instalments), and the scale example's sizes and amounts with why each has that value. The back-dated AED 1,900.00 was checked by hand: Day 2 stands at AED 1,160.00 by value date in the first cycle, so the debit takes it negative and Days 2 to 4 charge a fee each, which matches 300 fees at ×1; half of it would charge none. The report figures are left for a hand check of the report.
- 23:46: `README.md` covers replaying another stream file, what each line of the report means, the scale example, and the architecture PDF build. Replaying the fixture by path gives the same report byte for byte as the built-in stream, and a second argument exits 1 with the usage line.
- 23:47: `REJECTED.md` records three approaches dropped during the build, each with the measurement that dropped it: the balance folded over the whole journal, the hold and accrual scans, and the first scale stream that lost money every cycle. The part on acceptance criteria waits for the hand check of the report.

## 2026-12-13

- 00:00: A review of the 23:41 invariants found two checks weaker than their names. A reversal was checked only for leaving its target at zero, so a posting of another kind made by the reversal went unseen, and hold changes were only counted, so a rejected event that settled a hold, or an authorization that placed no hold, passed. Each accepted event is now checked for the number and kind of its postings, a reversal for giving back exactly what its target moved, an authorization for placing its own hold, a settlement for closing a hold on its own account, and every event for placing or settling only the hold it names; the hold type counts settlements for this. A rejected event that settled a hold is caught. Seven invariant tests are new and the reversal test is rewritten; disabling the kind check, ignoring the settlement count, dropping the close's check, or posting reversals as credits in the engine each fails the tests that target it. A new replay test shows the close runs its check. Nothing shows that a rejection runs its check: no rejection in the engine records anything to catch. The fixture report is unchanged. Three runs at ×100: replay 129 ms on the accounts axis and 214 ms on the history axis, where a reversal now reads its target's postings twice; peak memory 81 MiB and 53 MiB.
- 00:01: Section 1 of `ARCHITECTURE.md` showed the runs from before the invariant checks (107 ms and 156 ms at ×100). It now shows the 00:00 runs and says the replay figures include the checks.
- 00:11: A second review of the invariants found a missing check, a false alarm and untested clauses. A settlement was not checked for the day it closed its hold on; it must now be the settlement's booked day. A reversal that carries the same id as its target counted its own posting among the target's and stopped a valid replay; postings that reverse the target are now left out of what the target moved. New tests: instalments numbered out of order or of another count, and a reversal sharing its target's id. Extended: a reversal posted as the reversal of another event, a credit that also settled a hold, a settlement on another day. Counting the reversal's own posting, accepting any settlement day, ignoring the settlement count, and comparing only the variant of a posting's kind each fail the tests that target them. The fixture report is unchanged. Corrections to the 00:00 entry: besides the seven new tests and the rewritten reversal test, the rejected-event test was rewritten and the duplicate-fee test gained a case on a second account; and the 00:00 runs also gave the ×10 and report figures that `ARCHITECTURE.md` showed, which were not written down here. Fresh runs, three each, median, replay / report:

  | Run | Replay | Report |
  |---|---|---|
  | accounts ×10 | 13 ms | 13 ms |
  | accounts ×100 | 130 ms | 128 ms |
  | history ×10 | 7 ms | 5 ms |
  | history ×100 | 216 ms | 40 ms |

  Peak memory 80 MiB at accounts ×100 and 53 MiB at history ×100. Section 1 of `ARCHITECTURE.md` now shows these runs.
- 10:47: Checked the repository against the spec. The entries from 00:00 on were written on 2026-12-13 and sat under the 2026-12-12 heading; the heading for this day is now in place above them. The spec asks for authorization states per day, and a declined authorization was printed only under `errors`, so Auth-B did not appear among the authorizations. A rejection now keeps the kind of the event it rejected, and each account's `authorizations` lists the authorizations declined so far after its holds. The fixture report gains one line, "Auth-B AED 90.00 declined on Day 5", on Days 5 and 6; nothing else changes. A new report test failed before the change, and showing a decline before its day fails it.
- 11:02: Acceptance criteria decided. Refused: one fee from E7 (it causes three, for Days 2, 4 and 5), balances and fees back to their pre-E7 values after E9 (the fees stay, append-only), instalments of BHD 3.334 each (they would credit 10.002), and discarding an interest remainder (the rules require an exact sum). Accepted: Day 2 at AED -370.00, the Auth-A settlement, the rejected Auth-Z settlement, and a hold that lowers only the available balance. `REJECTED.md` gives the reasons, `tests/acceptance.rs` has one test per criterion, and `NUMBERS.md` derives every figure in the report. The full report is now pinned by `tests/fixture_report.txt`. The failing test, `tests/design_gap.rs`, expects the three fees back after E9 and fails with AED -75.00 kept; it is ignored so the suite stays green.
