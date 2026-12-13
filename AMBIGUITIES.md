# Ambiguities

Each entry gives the question, the readings considered, the one this code takes and why, and ends with the tests that pin the choice. Paths are relative to `ledger-core/`.

## 1. Replay order

E10 is booked on Day 5 but listed after E9, which is booked on Day 6.

- Options: replay the list as given; stable-sort by booked day; treat a booked day that goes backwards as an error.
- Choice: the list as given. Each event keeps the booked day it carries.
- Why: the spec says "replayed in this order". The only out-of-order pair touches two different accounts, so the order of events within each account is the same under both readings, and the report does not change. Rejecting E10 would leave ACC-002 with no activity and nothing to check on the BHD side.
- An event whose booked day is earlier than the day already reached keeps its booked day. Days already closed are not closed again for it, but the next close checks every day, so a late debit would still be charged its fee then. E10 is a credit, so it changes no fee, and sorting this stream by booked day gives the same report.
- Tests: `keeps_events_in_file_order_not_booked_order` (`src/parse.rs`), `a_late_event_keeps_its_booked_day_and_is_charged_at_the_next_close` (`src/replay/tests.rs`), `sorting_the_stream_by_booked_day_gives_the_same_report` (`tests/fixture.rs`).

## 2. Back-dated entries and the two time axes

E7 and E9 carry a value date (Day 2) earlier than the day they are booked (Day 5 and Day 6), so they change days that are already closed.

- Options: report only the balance as known now; report both the balance as known at each day's close and as known at the end of the window; never change a closed day.
- Choice: both axes. For day D, "as known at close" sums the postings with value date ≤ D and booked day ≤ D. "As known now" sums the postings with value date ≤ D, whatever their booked day. Days where the two differ are marked as restated.
- Why: the fee rule defines the closing balance by value date, and the first acceptance criterion asks for a day's balance "evaluated at end of Day 5", which only makes sense with two axes. An auditor needs both what was known then and what is known now. Never changing a closed day would contradict the value-date definition.
- The booked day is treated as the record time. E10 therefore counts in Day 5's "as known at close" view even though it appears after E9 in the list.
- Tests: `balance_counts_postings_by_value_date` and `a_back_dated_posting_changes_the_past_only_once_it_is_booked` (`src/journal.rs`), `renders_every_day_then_interest_then_fees_to_review` (`src/report/tests.rs`), which pins the "restated by later entries" mark.

## 3. Overdraft fees caused by a back-dated entry

- Options: reassess every affected day and let fees count in later balances; reassess but judge negativity without fees; assess only at a day's own close and never revisit it.
- Choice: reassess. Each day whose balance as known now is negative and which has no fee yet gets exactly one fee, with that day as value date and the current day as booked day. Fees are entries, so they count in every later day's balance and can push a later day below zero.
- Why: this is the literal reading of the rule ("once per day per account", the closing balance counts all entries with value date ≤ that day, the fee takes the assessed day as value date). The rule gives no reason to leave fees out of "all entries".
- Tests: `every_day_that_closes_negative_costs_one_fee`, `a_day_that_closes_at_zero_costs_nothing`, `a_back_dated_debit_charges_the_past_days_when_it_is_booked` and `a_fee_counts_in_the_balance_of_later_days` (`src/replay/tests.rs`); at run time, `a_second_fee_for_the_same_day_is_caught_at_the_close` (`src/replay/invariants/tests.rs`).

## 4. When fees are assessed

- Options: at the close of each booked day; immediately when a back-dated entry arrives.
- Choice: at the close of each booked day. One close process walks every day up to the current one, oldest first, and posts the fees that are due.
- Why: fees come from one place, and the order of events inside a day cannot change how many fees are charged. The rule itself is about the closing balance. A consequence is that an authorization later on the same day as a back-dated debit (E8 after E7) sees the debit but not the fees it will cause.
- Tests: `a_back_dated_debit_charges_the_past_days_when_it_is_booked` and `a_late_event_keeps_its_booked_day_and_is_charged_at_the_next_close` (`src/replay/tests.rs`). `criterion_5_holds_a_hold_lowers_the_available_balance_but_not_the_ledger_balance` (`tests/acceptance.rs`) pins the E8 consequence: E8 sees an available balance of AED -155.00, which counts E7 and no fee.

## 5. Fees after a reversal

E9 reverses E7, which caused fees.

- Options: keep the fees and flag them; keep them silently; reverse them automatically.
- Choice: keep them, and flag every fee whose day, as known now and without that fee, is no longer negative.
- Why: the rules give no refund policy, and each fee was correct on the facts known when it was charged. Reversing fees automatically would invent a policy. The flag hands the refund decision to a person, and it is computed from the journal, so fees need no link to the event that caused them.
- Limit: a fee that only an earlier flagged fee caused is not flagged itself, because its day stays negative while the earlier fee stands. The reviewer starts from the earliest flagged fee.
- Tests: `fees_stay_after_a_reversal_and_are_flagged_for_review` and `a_fee_is_judged_by_its_day_without_the_fee_itself` (`src/replay/tests.rs`), `lists_fees_whose_day_is_no_longer_negative_without_them` (`src/report/tests.rs`). The deliberately failing `fees_caused_only_by_a_reversed_debit_are_refunded` (`tests/design_gap.rs`) shows what this choice costs the customer.

## 6. Settlement with no authorization

E6 settles Auth-Z, which was never authorized.

- Options: reject it and report an error; post it as a forced debit; park it on a suspense account.
- Choice: reject it. No money moves, and the day's report lists the error.
- Why: in this model a settlement closes an existing hold. Moving money against a reference to nothing breaks the audit trail. A suspense account would add a third account and double entry that the spec does not have.
- Tests: `a_settlement_needs_an_open_authorization_on_the_same_account` (`src/replay/tests.rs`), `renders_every_day_then_interest_then_fees_to_review` (`src/report/tests.rs`) for the error line; at run time, `a_rejected_event_passes_only_if_it_recorded_nothing` (`src/replay/invariants/tests.rs`).

## 7. Settlement for less than the hold

Auth-A holds AED 200.00 and settles for AED 185.00.

- Options: the settlement closes the whole hold; it is a partial capture and the rest stays held; it is rejected as a mismatch.
- Choice: the settlement closes the hold. The account is debited 185.00 and the remaining 15.00 is released at once. A settlement above the held amount is rejected.
- Why: the model has no multiple captures and no hold expiry, so keeping the remainder would freeze the customer's money with no way to release it. TigerBeetle's two-phase transfers post a pending transfer for an amount up to the pending amount in the same way.
- Tests: `a_settlement_for_less_closes_the_hold_and_releases_the_rest` and `a_settlement_above_the_hold_is_rejected_and_the_hold_stays` (`src/replay/tests.rs`), `a_settlement_for_less_releases_the_rest` (`src/holds.rs`); at run time, `a_settlement_passes_only_once_it_has_closed_its_hold` (`src/replay/invariants/tests.rs`).

## 8. Authorization still open at the end of the window

Auth-B is never settled, but it never holds anything either: E8 is declined on Day 5 because the available balance is AED -155.00 (§4).

- Choice: an approved authorization that is never settled shows as an active hold on every day from the day it is placed. A declined one, like Auth-B, places no hold and is listed under authorizations as declined from the day of the decline. What happens after the window (expiry, release) is outside the model and is covered in the architecture document.
- Tests: `an_unsettled_hold_is_active_from_the_day_it_is_placed` (`src/holds.rs`), `a_hold_reduces_the_available_balance_but_not_the_ledger_balance` (`src/replay/tests.rs`), `an_authorization_appears_from_the_day_it_is_placed` and `a_declined_authorization_appears_from_the_day_it_is_declined` (`src/report/tests.rs`), `criterion_5_holds_a_hold_lowers_the_available_balance_but_not_the_ledger_balance` (`tests/acceptance.rs`).

## 9. Splitting E10 into three equal instalments

BHD 10.000 does not split into three equal parts at three decimal places.

- Options: the leftover minor units go to the first parts; they go to the last part; the event is rejected.
- Choice: the first parts. Each part gets the total divided by the count, rounded down, and the leftover minor units go one each to the first parts.
- Why: the parts always add up to the total, no two parts differ by more than one minor unit, and the result is deterministic. This is the allocation in Fowler's Money pattern (Patterns of Enterprise Application Architecture).
- Tests: `splits_bhd_ten_into_three_with_the_extra_fils_first`, `splits_an_amount_smaller_than_the_number_of_parts` and the property test `allocated_parts_always_sum_to_the_total` (`src/policy.rs`), `instalments_split_the_total_with_the_extra_fils_first` (`src/replay/tests.rs`).

## 10. Rounding the daily interest

- Options: round each day half-even and capitalize the sum; round each day half-up and capitalize the sum; round the total once and spread it back over the days.
- Choice: each day's accrual is computed exactly and rounded half-even to the currency's precision. The capitalized amount is the sum of the rounded accruals.
- Why: the sum matches the capitalized total by construction, which is the literal "rounded daily accruals". Half-even does not lean in one direction over many exact halves, unlike half-up. A total spread back over the days would make one day's figure depend on the others and is harder to check by hand.
- Tests: `accrual_rounds_to_the_nearest_minor_unit`, `accrual_rounds_exact_halves_to_even` and the property test `accrual_is_within_half_a_minor_unit_of_the_exact_amount` (`src/policy.rs`), `each_day_rounds_half_even_and_the_capitalization_is_their_sum` (`src/replay/tests.rs`).

## 11. Balances the interest is computed on

E7 and E9 change the balances of Day 2 to Day 4 after those days have closed.

- Options: compute every daily accrual at the end of Day 6 from the balances as known then; fix each day's accrual at its own close.
- Choice: compute them all at the end of Day 6, from each day's balance as known then, fees included.
- Why: there is one capitalization, at the end of the window, and by then every correction is known. Fixing accruals earlier would pay interest on balances already known to be wrong and would need correcting entries.
- Tests: `accruals_use_each_day_s_final_balance` (`src/replay/tests.rs`).

## 12. Closing Day 6

- Options: capitalize last; capitalize before the Day 6 fee check.
- Choice: fees and the Day 6 accrual first, on the balance before capitalization, then the single capitalization credit with Day 6 as value date. The report shows the capitalization on its own line.
- Why: the spec says "at end of Day 6", and this order avoids an accrual computed on a balance that already contains it.
- Tests: `the_capitalization_is_one_credit_on_day_6` (`src/replay/tests.rs`) pins the single credit and its Day 6 value date. No test targets the order of the Day 6 fee check, the Day 6 accrual and the capitalization.

## 13. An overdraft fee on the BHD account

The fee is set in AED. ACC-002 never goes negative in this stream, but the engine has to do something if it does.

- Options: report an error and post nothing; convert at a fixed rate; charge 25 in the account's own currency.
- Choice: report "no overdraft fee defined for BHD" for that day and post nothing.
- Why: the spec gives no exchange rate, and a made-up rate would be a number with no source. Charging BHD 25.000 would be roughly ten times the intended amount.
- Tests: `overdraft_fee_is_set_in_aed_only` (`src/policy.rs`), `a_negative_day_in_a_currency_without_a_fee_is_reported_once` (`src/replay/tests.rs`).

## 14. Where rejections are recorded

- Choice: rejected events never reach the journal, which holds only money movements. They go to a separate list of errors, also append-only, with the event, the day and the reason. The report prints them per day.
- Tests: `an_unknown_account_or_a_foreign_currency_moves_no_money` (`src/replay/tests.rs`), `renders_every_day_then_interest_then_fees_to_review` (`src/report/tests.rs`); at run time, `a_rejected_event_passes_only_if_it_recorded_nothing` (`src/replay/invariants/tests.rs`).

## 15. Event amounts of zero or below

- Choice: the parser rejects an event with an amount of zero or below. Direction comes from the event type (credit, debit, settlement), so a signed amount would be a second, conflicting source of direction.
- Tests: `rejects_malformed_records` (`src/parse.rs`), which includes a zero amount.

## 16. Interest in an Islamic bank

An Islamic bank would usually not pay interest on a balance and would frame a return on deposits as profit under a contract such as mudarabah. The spec asks for daily interest, so the code implements the rule as written.
- Tests: `accrual_is_four_hundredths_of_a_percent` and `balances_at_or_below_zero_earn_nothing` (`src/policy.rs`) pin the rule as the spec states it.
