# Numbers

Every constant the code uses, where it comes from, and why it has that value. The last section derives every figure in the fixture report. Paths are relative to `ledger-core/`.

## Set by the spec

| Value | In the code | Why this value |
|---|---|---|
| Day 1 to Day 6 | `Day::FIRST`, `Day::LAST` in `src/day.rs` | The spec's window. A day outside it does not parse. Test: `accepts_only_days_inside_the_window`. |
| AED 2 decimals, BHD 3 | `Currency::minor_digits` in `src/money.rs` | The spec sets them, and they are the ISO 4217 minor units of both currencies. Amounts are whole minor units in an `i64`, so nothing smaller than a fils exists to drift. An amount written with another number of decimals does not parse. Tests: `rejects_amounts_with_the_wrong_number_of_decimals`, `displays_with_the_currency_precision`. |
| Overdraft fee AED 25.00, stored as 2,500 fils | `overdraft_fee` in `src/policy.rs` | The spec's fee. There is no BHD fee because the spec gives no exchange rate (`AMBIGUITIES.md` §13). Test: `overdraft_fee_is_set_in_aed_only`. |
| 0.04% a day, stored as 4 / 10,000 | `DAILY_RATE_NUMERATOR`, `DAILY_RATE_DENOMINATOR` in `src/policy.rs` | The spec's rate, kept as an exact fraction because 0.0004 has no exact binary floating-point value. The balance times 4 is taken in `i128`, so it cannot overflow for any balance an `i64` holds. Tests: `accrual_is_four_hundredths_of_a_percent`, `accrual_handles_the_largest_balance`. |
| No interest on a balance at or below zero | `daily_accrual` in `src/policy.rs` | The spec pays interest on positive balances only. Test: `balances_at_or_below_zero_earn_nothing`. |
| Available balance at or above zero after a hold | `Engine::authorize` in `src/replay.rs` | The spec says "remains at or above zero", so an authorization may use the whole available balance and not one minor unit more. Test: `an_authorization_may_use_the_whole_available_balance_but_not_more` in `src/replay/invariants/tests.rs`. |

## Chosen here

| Value | In the code | Why this value |
|---|---|---|
| Daily accrual rounded half-even | `divide_half_even` in `src/policy.rs` | Half-up rounds every exact half up; half-even sends each to the nearest even unit, so ties do not all err in one direction (`AMBIGUITIES.md` §10). Tests: `accrual_rounds_exact_halves_to_even`, `accrual_rounds_to_the_nearest_minor_unit`, and the property test `accrual_is_within_half_a_minor_unit_of_the_exact_amount`. |
| Leftover minor units go one each to the first parts | `allocate` in `src/policy.rs` | The parts always sum to the total and differ by at most one minor unit. Putting the extra on the last part would meet both conditions as well; what matters is that the rule is fixed and written down (`AMBIGUITIES.md` §9). Tests: `splits_bhd_ten_into_three_with_the_extra_fils_first` and the property test `allocated_parts_always_sum_to_the_total`. |

## Scale example

These live in `examples/scale.rs` and only drive the measurements in `WORKLOG.md` and `ARCHITECTURE.md`.

| Value | Why this value |
|---|---|
| 100 accounts, 10 events each | Ten events are one cycle of the pattern, and the cycle uses every event kind except the instalment credit. A hundred accounts make the ×1 stream 1,000 events, which replays in milliseconds, and ×100 reaches 100,000 events, where the first version of the journal took 87.6 s to replay. |
| Factors 1, 10 and 100 | Three points a factor of ten apart show whether time grows with the input or faster. |
| Opening balance AED 500.00 | With it no authorization is declined at any factor: every run has 0 rejections. |
| Back-dated debit AED 1,900.00 | In the first cycle the debit lands on Day 2, whose balance by value date is AED 1,160.00, so it takes the account below zero and the fee path runs: Days 2 to 4 close negative, three fees per account, 300 at ×1. Half of it, AED 950.00, would leave Day 2 at AED 210.00 and charge nothing. |
| Credit AED 1,900.00 | Equal to the back-dated debit, so the cycle ends AED 630.00 up before fees. The first version credited AED 5.00 here, lost money every cycle and rejected 1,800 events at history ×10. |

## Report figures

Every figure in the report of `cargo run -p ledger-replay`, in the order it appears. The whole report is pinned by `tests/fixture_report.txt`.

### ACC-001 (AED)

| Figure | How it is derived |
|---|---|
| Day 1 closing AED 250.00 | E1 credits 1,200.00 and E2 debits 950.00, both with value Day 1. |
| Day 2 closing AED 250.00, available AED 50.00 | Nothing is posted on Day 2. E3 places the Auth-A hold of 200.00, which lowers the available balance only: 250.00 - 200.00. |
| Day 3 closing AED 650.00, available AED 450.00 | E4 credits 400.00 with value Day 3. The hold is still open: 650.00 - 200.00. |
| Day 4 closing AED 465.00, available AED 465.00 | E5 settles Auth-A for 185.00: 650.00 - 185.00. The hold closes and the other 15.00 is released, so nothing is held at the close. |
| E6 rejected, unknown authorization | Auth-Z was never placed (`REJECTED.md`, criterion 4). |
| E8 rejected, available AED -155.00 | When E8 arrives on Day 5, E7 is already in: 250.00 - 620.00 + 400.00 - 185.00 = -155.00, with no hold open. A hold of 90.00 would leave -245.00, below zero. |
| Fees for Days 2, 4 and 5, AED 25.00 each, booked Day 5 | The Day 5 close checks Days 1 to 5 in order, each with the fees already charged for earlier days. Day 2: 250.00 - 620.00 = -370.00, charged. Day 3: -370.00 - 25.00 + 400.00 = 5.00, not charged. Day 4: 5.00 - 185.00 = -180.00, charged. Day 5: -180.00 - 25.00 = -205.00, charged. |
| Day 5 closing AED -230.00 | -205.00 less the Day 5 fee. The Day 5 available balance is the same, as no hold is open. |
| Day 6: no new fee | E9 credits 620.00 with value Day 2. With the three fees in place, Days 2 to 6 stand at 225.00, 625.00, 415.00, 390.00 and 390.00, none below zero, and Days 2, 4 and 5 already have their fee. |
| As known at end, Days 2 to 5: AED 225.00, 625.00, 415.00, 390.00 | The same days counting every entry booked in the window, E9 and the fees included. Day 1 is unchanged at 250.00. |
| Interest AED 0.10, 0.09, 0.25, 0.17, 0.16, 0.16 | 0.04% of each day's final balance: 250.00, 225.00, 625.00, 415.00, 390.00, 390.00. Days 4 to 6 round 0.166 and 0.156 to the nearest fils; neither is a tie, so half-even and half-up agree here. |
| Capitalized AED 0.93, Day 6 closing AED 390.93 | 0.10 + 0.09 + 0.25 + 0.17 + 0.16 + 0.16, credited with value Day 6 on top of 390.00. |
| Fees to review: Days 2, 4 and 5 | Each day without its own fee: Day 2 at 250.00, Day 4 at 440.00, Day 5 at 415.00. None is negative, so all three are flagged. |

### ACC-002 (BHD)

| Figure | How it is derived |
|---|---|
| Days 1 to 4 closing BHD 0.000 | Opening balance, nothing posted. |
| E10 instalments BHD 3.334, 3.333, 3.333 | 10.000 is 10,000 fils, three parts of 3,333 with 1 fils left over, which goes to the first part (`REJECTED.md`, criterion 7). |
| Day 5 closing BHD 10.000 | The three instalments, all with value Day 5. |
| Interest BHD 0.004 on Days 5 and 6 | 0.04% of 10.000 is exactly 0.004. Days 1 to 4 earn nothing on a zero balance. |
| Capitalized BHD 0.008, Day 6 closing BHD 10.008 | 0.004 + 0.004, credited with value Day 6. |
