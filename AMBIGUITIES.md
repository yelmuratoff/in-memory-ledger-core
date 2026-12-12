# Ambiguities

Each entry gives the question, the readings considered, the one this code takes and why. Test names are added as the tests land.

## 1. Replay order

E10 is booked on Day 5 but listed after E9, which is booked on Day 6.

- Options: replay the list as given; stable-sort by booked day; treat a booked day that goes backwards as an error.
- Choice: the list as given. Each event keeps the booked day it carries.
- Why: the spec says "replayed in this order". The only out-of-order pair touches two different accounts, so the order of events within each account is the same under both readings, and the report does not change. Rejecting E10 would leave ACC-002 with no activity and nothing to check on the BHD side.
- An event whose booked day is earlier than the day already reached keeps its booked day. Days already closed are not closed again for it, but the next close checks every day, so a late debit would still be charged its fee then. E10 is a credit, so it changes no fee, and sorting this stream by booked day gives the same report.

## 2. Back-dated entries and the two time axes

E7 and E9 carry a value date (Day 2) earlier than the day they are booked (Day 5 and Day 6), so they change days that are already closed.

- Options: report only the balance as known now; report both the balance as known at each day's close and as known at the end of the window; never change a closed day.
- Choice: both axes. For day D, "as known at close" sums the postings with value date ≤ D and booked day ≤ D. "As known now" sums the postings with value date ≤ D, whatever their booked day. Days where the two differ are marked as restated.
- Why: the fee rule defines the closing balance by value date, and the first acceptance criterion asks for a day's balance "evaluated at end of Day 5", which only makes sense with two axes. An auditor needs both what was known then and what is known now. Never changing a closed day would contradict the value-date definition.
- The booked day is treated as the record time. E10 therefore counts in Day 5's "as known at close" view even though it appears after E9 in the list.

## 3. Overdraft fees caused by a back-dated entry

- Options: reassess every affected day and let fees count in later balances; reassess but judge negativity without fees; assess only at a day's own close and never revisit it.
- Choice: reassess. Each day whose balance as known now is negative and which has no fee yet gets exactly one fee, with that day as value date and the current day as booked day. Fees are entries, so they count in every later day's balance and can push a later day below zero.
- Why: this is the literal reading of the rule ("once per day per account", the closing balance counts all entries with value date ≤ that day, the fee takes the assessed day as value date). The rule gives no reason to leave fees out of "all entries".

## 4. When fees are assessed

- Options: at the close of each booked day; immediately when a back-dated entry arrives.
- Choice: at the close of each booked day. One close process walks every day up to the current one, oldest first, and posts the fees that are due.
- Why: fees come from one place, and the order of events inside a day cannot change how many fees are charged. The rule itself is about the closing balance. A consequence is that an authorization later on the same day as a back-dated debit (E8 after E7) sees the debit but not the fees it will cause.

## 5. Fees after a reversal

E9 reverses E7, which caused fees.

- Options: keep the fees and flag them; keep them silently; reverse them automatically.
- Choice: keep them, and flag every fee whose day, as known now and without that fee, is no longer negative.
- Why: the rules give no refund policy, and each fee was correct on the facts known when it was charged. Reversing fees automatically would invent a policy. The flag hands the refund decision to a person, and it is computed from the journal, so fees need no link to the event that caused them.
- Limit: a fee that only an earlier flagged fee caused is not flagged itself, because its day stays negative while the earlier fee stands. The reviewer starts from the earliest flagged fee.

## 6. Settlement with no authorization

E6 settles Auth-Z, which was never authorized.

- Options: reject it and report an error; post it as a forced debit; park it on a suspense account.
- Choice: reject it. No money moves, and the day's report lists the error.
- Why: in this model a settlement closes an existing hold. Moving money against a reference to nothing breaks the audit trail. A suspense account would add a third account and double entry that the spec does not have.

## 7. Settlement for less than the hold

Auth-A holds AED 200.00 and settles for AED 185.00.

- Options: the settlement closes the whole hold; it is a partial capture and the rest stays held; it is rejected as a mismatch.
- Choice: the settlement closes the hold. The account is debited 185.00 and the remaining 15.00 is released at once. A settlement above the held amount is rejected.
- Why: the model has no multiple captures and no hold expiry, so keeping the remainder would freeze the customer's money with no way to release it. TigerBeetle's two-phase transfers post a pending transfer for an amount up to the pending amount in the same way.

## 8. Authorization still open at the end of the window

Auth-B is never settled.

- Choice: Auth-B shows as an active hold on every day from Day 5. What happens after the window (expiry, release) is outside the model and is covered in the architecture document.

## 9. Splitting E10 into three equal instalments

BHD 10.000 does not split into three equal parts at three decimal places.

- Options: the leftover minor units go to the first parts; they go to the last part; the event is rejected.
- Choice: the first parts. Each part gets the total divided by the count, rounded down, and the leftover minor units go one each to the first parts.
- Why: the parts always add up to the total, no two parts differ by more than one minor unit, and the result is deterministic. This is the allocation in Fowler's Money pattern (Patterns of Enterprise Application Architecture).

## 10. Rounding the daily interest

- Options: round each day half-even and capitalize the sum; round each day half-up and capitalize the sum; round the total once and spread it back over the days.
- Choice: each day's accrual is computed exactly and rounded half-even to the currency's precision. The capitalized amount is the sum of the rounded accruals.
- Why: the sum matches the capitalized total by construction, which is the literal "rounded daily accruals". Half-even does not lean in one direction over many exact halves, unlike half-up. A total spread back over the days would make one day's figure depend on the others and is harder to check by hand.

## 11. Balances the interest is computed on

E7 and E9 change the balances of Day 2 to Day 4 after those days have closed.

- Options: compute every daily accrual at the end of Day 6 from the balances as known then; fix each day's accrual at its own close.
- Choice: compute them all at the end of Day 6, from each day's balance as known then, fees included.
- Why: there is one capitalization, at the end of the window, and by then every correction is known. Fixing accruals earlier would pay interest on balances already known to be wrong and would need correcting entries.

## 12. Closing Day 6

- Options: capitalize last; capitalize before the Day 6 fee check.
- Choice: fees and the Day 6 accrual first, on the balance before capitalization, then the single capitalization credit with Day 6 as value date. The report shows the capitalization on its own line.
- Why: the spec says "at end of Day 6", and this order avoids an accrual computed on a balance that already contains it.

## 13. An overdraft fee on the BHD account

The fee is set in AED. ACC-002 never goes negative in this stream, but the engine has to do something if it does.

- Options: report an error and post nothing; convert at a fixed rate; charge 25 in the account's own currency.
- Choice: report "no overdraft fee defined for BHD" for that day and post nothing.
- Why: the spec gives no exchange rate, and a made-up rate would be a number with no source. Charging BHD 25.000 would be roughly ten times the intended amount.

## 14. Where rejections are recorded

- Choice: rejected events never reach the journal, which holds only money movements. They go to a separate list of errors, also append-only, with the event, the day and the reason. The report prints them per day.

## 15. Event amounts of zero or below

- Choice: the parser rejects an event with an amount of zero or below. Direction comes from the event type (credit, debit, settlement), so a signed amount would be a second, conflicting source of direction.

## 16. Interest in an Islamic bank

An Islamic bank would usually not pay interest on a balance and would frame a return on deposits as profit under a contract such as mudarabah. The spec asks for daily interest, so the code implements the rule as written.
