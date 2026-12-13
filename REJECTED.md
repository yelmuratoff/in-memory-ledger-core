# Rejected

## Acceptance criteria

The criteria are numbered here in the order the spec lists them. Each was checked against the rules and against the replay, and each has a test in `ledger-core/tests/acceptance.rs` whose name starts with its number. Four are wrong and refused; the other four hold. The figures below are derived step by step in `NUMBERS.md`.

### Refused

**2. "E7 causes exactly one overdraft fee to be assessed, on Day 2."** E7 causes three. It is booked on Day 5 with value Day 2, so the Day 5 close looks at every day from Day 1 with E7 in place. Day 2 closes at AED -370.00 and is charged. Day 3 stands at AED 5.00 with the Day 2 fee counted, so it is not. Day 4 falls to AED -180.00 after the Auth-A settlement and Day 5 to AED -205.00, so both are charged. Without E7, and E9, which only reverses it, no day of ACC-001 closes negative and no fee is charged. The rule charges every day that closes negative, not only the value day of the entry that made it negative. Even a reading that checks only the day being closed charges one fee, but for Day 5, not Day 2. Test: `criterion_2_is_rejected_e7_causes_three_fees_not_one`.

**6. "After E9, all balances and fees return to their pre-E7 values."** The ledger is append-only, so E9 adds a credit of AED 620.00 on Day 2 and the three fees stay. Before E7 there were no fees; after E9 there are three, AED 75.00 in all. Every day from Day 2 on stands AED 25.00 to AED 75.00 below where it would be without E7: Day 2 at AED 225.00 instead of AED 250.00, Day 4 at AED 415.00 instead of AED 465.00. The fees are flagged for review because their days are no longer negative without them (`AMBIGUITIES.md` §5). Refunding them would be a policy the spec does not set, and the one failing test, `tests/design_gap.rs`, shows that gap. Test: `criterion_6_is_rejected_after_e9_the_fees_stay_and_the_balances_differ_from_before_e7`.

**7. "The three BHD instalments in E10 must each be BHD 3.334."** Three parts of BHD 3.334 credit BHD 10.002, two fils more than E10 carries, and BHD is stored to the fils, so the extra cannot round away. BHD 10.000 does not split into three equal parts at three decimals. The closest split is one part of BHD 3.334 and two of BHD 3.333, which sum to the total; which part takes the extra fils is a choice (`NUMBERS.md`, `AMBIGUITIES.md` §9). Test: `criterion_7_is_rejected_three_parts_of_3_334_would_credit_10_002`.

**8. "If the rounded daily interest accruals do not sum to the capitalized total, the remainder is discarded."** The rules require the rounded accruals to sum exactly to the capitalized total, so a remainder is a defect to fix, not an amount to drop. Discarding it would capitalize a figure that no accrual line supports. The case is real in this scenario: the unrounded accruals on ACC-001 add up to AED 0.918, which rounds to AED 0.92, while the rounded daily accruals add up to AED 0.93. Here the capitalization is posted as the sum of the rounded accruals, so no remainder exists: AED 0.93 on ACC-001 and BHD 0.008 on ACC-002. Test: `criterion_8_is_rejected_the_capitalization_is_the_sum_of_the_rounded_accruals`.

### Accepted

**1. "The Day 2 closing ledger balance, evaluated at end of Day 5 and before any fee is assessed, is AED −370.00."** E1 and E2 leave AED 250.00, and E7 takes AED 620.00 with value Day 2. The Auth-A hold is not in a ledger balance, and E4 and E5 carry later value dates. Test: `criterion_1_holds_day_2_stands_at_minus_370_at_the_end_of_day_5_before_fees`.

**3. "The Day 4 settlement of Auth-A must be accepted."** Auth-A holds AED 200.00 on ACC-001 and settles there for AED 185.00, inside the hold. The hold closes and AED 15.00 is released (`AMBIGUITIES.md` §7). Test: `criterion_3_holds_the_day_4_settlement_of_auth_a_is_accepted`.

**4. "Any settlement referencing an authorization ID not present in the ledger must be rejected and the funds must not leave the account."** E6 settles Auth-Z, which was never placed; it is rejected and posts nothing (`AMBIGUITIES.md` §6). A card network can still present a clearing with no matching authorization, and a production ledger would park it for review rather than drop it. This core has no suspense account, so for this core the criterion holds. Test: `criterion_4_holds_a_settlement_for_an_unknown_authorization_moves_no_money`.

**5. "If Auth-B is approved, its hold reduces available balance but not ledger balance."** Auth-B is declined: when E8 arrives on Day 5 the available balance is AED -155.00. The rule it states holds for every hold, and Auth-A shows it: on Day 2 the ledger balance is AED 250.00, AED 200.00 is held, and AED 50.00 is available. Test: `criterion_5_holds_a_hold_lowers_the_available_balance_but_not_the_ledger_balance`.

## Approaches abandoned during the build

### A balance folded over the whole journal

The first journal computed a balance by adding up every posting in the journal and keeping the ones on the account. It was the simplest correct version, and the tests passed on it. The scale example showed what it cost: each balance, fee check and reversal paid for the whole journal, so at 10,000 accounts and 100,000 events a replay took 87.6 s and the report 98.8 s, and ten times the accounts cost 67 to 94 times the replay time. The journal now keeps the positions of each account's postings and reads only that account. The replay went to 0.40 s and the report to 3.6 s at the same size, with the same report byte for byte (`WORKLOG.md`, 17:55 and 17:57).

### Holds and accruals found by scanning

After the journal index, the next measurements pointed at two more scans of the same kind. Every authorization, settlement and report line looked through every hold, and the interest section looked through every accrual for each account. Holds are now found by authorization id and listed per account, and the accruals are grouped once. At accounts ×100 the replay went from 408 ms to 107 ms and the report from 3,543 ms to 128 ms (`WORKLOG.md`, 23:35 and 23:36). The interest scan was found by taking it out as a probe and timing the report without it, before any change was made.

### A scale stream that lost money

The first version of the scale stream credited AED 5.00 where it now credits AED 1,900.00, so every ten-event cycle left the account worse off. Later authorizations were declined and their settlements then failed as unknown: history ×10 produced 1,800 rejections, so 18% of that run's events moved no money and the run did not measure the stream it was meant to. The credit now matches the back-dated debit and every run has 0 rejections (`WORKLOG.md`, 17:55, and `NUMBERS.md`).
