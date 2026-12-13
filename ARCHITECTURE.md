---
title-meta: "In-Memory Account Ledger Core: Architecture and Trade-offs"
mainfont: Charter
monofont: Menlo
fontsize: 10pt
geometry: margin=1.6cm
colorlinks: true
header-includes: |
  ```{=latex}
  \usepackage{etoolbox}
  \AtBeginEnvironment{longtable}{\small\renewcommand{\arraystretch}{1.25}}
  ```
---

```{=latex}
\begin{center}{\Large\bfseries In-Memory Account Ledger Core: Architecture and Trade-offs}\end{center}
```

Every number below comes from this repository. The scale figures come from `cargo run --release --example scale -- <accounts|history> <factor>`, a deterministic stream of 100 accounts with 10 events each, multiplied either in accounts or in events per account, run single-threaded in a release build on one laptop. `WORKLOG.md` has the raw runs.

# 1. Append-only at scale

**What broke first was my own read path.** A balance was a fold over the whole journal, and a day close asks for one balance per account and day, so each account's checks got slower as every other account grew. At 100× (10,000 accounts, 100,000 events) a replay took 87.6 s and the report 98.8 s, and each tenfold step in accounts cost 67 to 94 times the replay time. The fix was structural: the journal now records the positions of each account's postings, and balances, fee checks, reversals and the report read one account only. The measurements then showed two smaller scans of the same kind: every hold was scanned for each authorization, settlement and report line, and every accrual for each account in the interest section. Holds are now found by authorization id and listed per account, and the accruals are grouped once. After each change the fixture report and the full-report test came out byte for byte the same.

| Run | Events | Replay before | Replay after | Report before | Report after |
|---|--:|--:|--:|--:|--:|
| accounts ×10 | 10,000 | 934 ms | 13 ms | 1,016 ms | 13 ms |
| accounts ×100 | 100,000 | 87.6 s | 130 ms | 98.8 s | 128 ms |
| history ×10 | 10,000 | 176 ms | 7 ms | 81 ms | 5 ms |
| history ×100 | 100,000 | 12.0 s | 216 ms | 0.8 s | 40 ms |

The replay figures after the change include the invariant checks that run after every event and every close. On the accounts axis both now grow about as fast as the input or slower. Replay on the history axis does not: 31 times for ten times the events per account. Peak memory is 80 MiB at accounts ×100, of which 24 MB is the report string, and 53 MiB at history ×100. Memory does not break first; time does.

**Where state still grows without bound.** Four places, in the order they will hurt:

1. *The close looks back to Day 1.* Any back-dated entry can turn any earlier day negative, so every close re-checks every day since the window opened, and each check folds the account's history. Over six days that is harmless. In production the window is the life of the account, and the close of day N does N checks per account, each over a history that also grows with N.
2. *Each account's history.* Append-only is a rule, so the history only grows, and a balance is recomputed from the opening balance. The history axis shows it: replay went from 7 ms to 216 ms for ten times the events per account.
3. *Closed holds.* A settled hold stays in its account's list, and each authorization walks that list to sum what is still held, so an account pays for every authorization it ever had.
4. *Seen event ids.* Duplicate detection keeps every event id forever.

**The cheapest structural change that defers this is a balance snapshot at each close.** The two time axes are what make it safe. Once day D has closed, every balance "as known at the close of D" is final, because any later posting carries a booked day after D. So the close can store, per account, the balance of each value day as known at that close. A later balance is that snapshot plus the postings booked since, which are only today's postings and the late ones. The same bookkeeping tells the close where to start: the earliest value day touched by a posting booked since the last close. Days before it cannot have changed, so the look-back shrinks from the whole history to the reach of the latest back-dated entry. The snapshot is a derived view, not a mutation, so the journal stays append-only, and the test for it is cheap: a property test that snapshot plus delta always equals the full fold.

The per-account indexes are built and measured; the snapshot is not built. I would build it before the window grows past a few weeks, then keep a running total of each account's open holds and bound duplicate detection by an idempotency window. The per-account index is also the natural partition key once the journal leaves a single process.

# 2. Value-dated entries in production

A value-dated entry gives every past day two balances: the one the bank knew at that day's close, and the one it knows now. The model keeps both because each posting carries a booked day and a value day, and the report marks a day whose balance a later entry restated. In production each consumer of a past balance has to pick one of the two, and the operational surface is the list of consumers that can pick wrong.

- **Statements.** A statement already sent showed the balance as known then. A later back-valued entry must appear on the next statement in the period it was booked, with its value date shown, and must not silently rewrite the old one.
- **Fees.** A back-valued debit can create fees for past days, and a back-valued credit or reversal can make a fee unjustified. The model charges the first at the next close and lists the second for review (`AMBIGUITIES.md` §3, §5); in production that list is a refund queue with an owner and a deadline.
- **Profit accrual.** Accruals here are computed once, at the end, on final balances. A live bank accrues daily, so a back-valued entry calls for an adjustment booked today for every accrual day it reaches.
- **Reconciliation and reporting.** The general ledger closes accounting periods; a back-valued entry that reaches into a closed period has to be booked in the open one with its value date preserved, which is what the two axes already do. Returns already filed on a past date were built on the balance as known then.
- **Abuse.** Choosing a value date moves fees and profit. It is the lever someone would use to waive a fee or shift profit without a visible refund.

**I found no CBUAE rule on value dating itself; the regulatory surface comes from the rules on what it touches.** A full-text search of the CBUAE Rulebook for "value date" and "back value" found nothing on customer accounts (searched 12 December 2026; circulars outside the Rulebook were not searched). The rules that apply:

- *Statements.* At least monthly, with the opening balance, each deposit and withdrawal, profit credited, fees by amount and type, and the closing balance [C1, 2.1.2.9]. A back-valued entry changes a closing balance that was already reported. The Rulebook does not say how the next statement reconciles to it, so the bank has to decide and document it: I would open the next statement at the balance already sent and list the late entry under the period it was booked, with its value date.
- *Errors.* When the bank's own error or omission costs a customer money, every affected customer is corrected, the refund is paid immediately without a claim, each customer is told within 10 business days, and a system-wide error is reported to the CBUAE at once [C2, 5.1.1.38-5.1.1.42]. A back-valued correction of the bank's own posting falls under this. Whether a fee left without grounds by a merchant's reversal is the bank's error is a question for compliance, not for the ledger, and is why the model flags such fees rather than refunding or ignoring them.
- *Fees.* Every fee must be disclosed with its calculation method [C1, 2.1.1.37-2.1.1.38], and a new fee needs CBUAE approval [C2, 5.1.1.22]. An overdraft fee caused by a debit booked days after its value date is a fee the customer could not see coming. Whether it is fair to charge it is a question I would put to compliance before launch.
- *Complaints.* Acknowledged within 2 business days, answered within 30 [C3, 8.1.2.5, 8.1.3.7], with escalation to Sanadak, the CBUAE's ombudsman unit [C6]. A dispute about a restated day has to be answered with both balances, as known then and as known now, inside that window.
- *Records.* Transaction records are kept at least five years, organised so that individual transactions can be reconstructed [C4, Art. 25]. An append-only journal with both dates on every posting meets this directly; a balance overwritten in place would not.
- *Reporting.* Erroneous data in a regulatory return is fined AED 50,000 per violation [C5, Art. 8]. Whether a restated past balance forces a return already filed to be resubmitted is something I could not settle from the text.
- *Islamic products.* For Shari'ah-compliant financing, a late-payment charge must be based on administrative cost, go to charity, and carry no remuneration for the bank [C1, 2.1.3.12]. That clause is about financing, not current accounts, so whether a flat overdraft fee booked as income fits an Islamic current account at all is for the Shari'ah committee.

**The control I would add before going live is a gate on back-valued entries.** Any entry whose value date is earlier than its booked date carries a reason code. One that reaches a day already closed, or changes a fee or profit already posted, also needs a second approver, and the close publishes a restatement record for it the same day: the account, the days whose balance changed, and the fee and profit differences. That record feeds the refund decision and its 10-day notice, the complaint answer, and the check on filed returns. The ledger already computes everything the record needs, because it keeps both axes; what is missing is the gate and the owner.

# 3. Authorization lifecycle

In this model a hold is placed by an authorization and closed only by a settlement on the same account. Every other path either never creates the hold, or leaves it open.

| How it ends here | Real-world scenario | Behaviour I would mandate |
|------------|----------|------------------------|
| **Settled for less than the hold.** The hold closes and the rest is released at once (`AMBIGUITIES.md` §7). | A pre-authorization above the final bill: a hotel deposit, a fuel pump, a restaurant before the tip. | Release the remainder only when the clearing is marked final. Accept several clearings against one authorization, as with a split shipment, until the final one or expiry. Here a second clearing is rejected because the hold has already closed. |
| **Never ends.** An approved authorization that is never settled stays open past the end of the window (§8). Auth-B would, had it not been declined. | The merchant never presents: a cancelled order, an offline terminal, a lost clearing file. | Expire the hold at the end of the authorization validity period the scheme sets [V2], and release it with a recorded event. A presentment that arrives after expiry is still posted, even into a negative balance, and the overdraft rules then apply. |
| **Never placed.** Declined for insufficient available balance, an unknown account or a currency mismatch. | A decline at the point of sale. | What the model already does: a decline code, no hold, and a recorded decision with the balance it was based on, which is the evidence in any dispute. |
| **Never placed, as a duplicate.** A second authorization with the same id is rejected. | A network retry after a timeout. | Make it idempotent. The same id with the same payload returns the original decision; the same id with a different payload is rejected and alerted. Rejecting a retry of an approved authorization would look like a decline to the merchant. |
| **Left open by a failed settlement.** A settlement above the hold, from another account, or after the hold closed is rejected and the hold stays (§7). | A tip or fuel overage, FX movement between authorization and clearing, a misrouted or duplicated clearing. | Accept an overage within a tolerance per merchant category; Visa does not let an estimated authorization include a tip, so a tipped bill clears above its hold [V2]. A clearing with no valid authorization, or a late one, is something the issuer disputes with the acquirer [V1, §11.9.3], so rejecting it on the account only moves the problem into reconciliation. Anything outside tolerance posts and goes to an exceptions queue. |
| **Cannot be voided.** A reversal that targets an authorization is rejected, because an authorization moved no money. | The merchant cancels before clearing, or lowers the amount. | An explicit authorization-reversal event that releases all or part of the hold, plus incremental authorizations that raise it, which Visa defines for merchants whose final amount is not known [V2]. |

The mirror case is a settlement with no authorization at all. The model rejects it (§6). In production it is a forced post, and the behaviour I would mandate is to post it to the account and open an exception, not to drop it, for the same reason as the overage.

# 4. What I cut and why

Each cut kept the build inside the spec. The right column is what each one leaves for production.

| Cut | Production risk it defers |
|-----------------|-----------------|
| One process, in memory, one thread, no persistence. | A crash loses everything. There is no durability, no concurrency control, and ordering is only as good as the single input stream. |
| Single-entry postings on customer accounts; no general-ledger legs for fee income, interest expense or suspense. | No trial balance, so the ledger cannot be reconciled with the general ledger or with nostro accounts, and a bug that creates money leaves no imbalance to find. |
| Days only: no clock, cut-off time, time zone or business calendar. | "Which day was it booked" becomes a dispute around midnight, and value-date rules usually depend on a cut-off. |
| The close checks every day from Day 1. | Close time grows with the age of the account (§1). |
| Fee policy in code: AED 25.00 and no fee for BHD, which is reported as an error rather than charged (§13). | Fee changes need a release, there is no versioned fee schedule, and a replay after a change would charge history at the new rate. |
| Fees made unnecessary by a reversal are flagged for review, not refunded (§5); a fee caused only by an earlier flagged fee is not flagged itself. | A customer stays overcharged until someone acts on the flag, and the reviewer has to start from the earliest flagged fee. |
| Interest is a simple daily rate on final balances, rounded half-even per day, with no day-count convention, and it is interest, not profit (§16). | An Islamic bank cannot ship it as is; returns on deposits need a profit model and its own disclosure. |
| Holds have no expiry, void, increment, multiple captures or tolerance (§3). | Customer money stays frozen and real clearings get rejected. |
| A reversal takes back a whole event; no partial reversal or adjustment. | A partial refund has to be booked as a new credit and loses its link to the original. |
| Events are trusted: ids are unique only within one parsed file, with no source authentication and no schema version. | Replays across files can double-post, and a malformed producer is indistinguishable from a real event. |
| A money overflow or journal error aborts the whole replay. | One bad account stops every account. It should be quarantined and the rest should go on. |
| Two currencies, one per account, no FX. | Multi-currency accounts and conversion at a rate on a value date are new design, not configuration. |

# References

- [V1] Visa, *Visa Core Rules and Visa Product and Service Rules*, edition October 2026, §11.9.3 Dispute Condition 11.3: No Authorization/Late Presentment. <https://usa.visa.com/dam/VCOM/download/about-visa/visa-rules-public.pdf>
- [V2] Visa, *Authorization and Reversal Processing Requirements for Merchants*, 29 October 2024. <https://usa.visa.com/content/dam/VCOM/regional/na/us/support-legal/documents/authorization-and-reversal-processing-best-practices-for-merchants.pdf>
- [C1] CBUAE, *Consumer Protection Standards* (N 1158/2021, in force), Article 2: Disclosure and Transparency. <https://rulebook.centralbank.ae/en/rulebook/consumer-protection-standards>
- [C2] CBUAE, *Consumer Protection Standards*, Article 5: Business Conduct. <https://rulebook.centralbank.ae/en/rulebook/article-5-business-conduct>
- [C3] CBUAE, *Consumer Protection Standards*, Article 8: Complaint Management and Complaint Resolution. <https://rulebook.centralbank.ae/en/rulebook/article-8-complaint-management-and-complaint-resolution>
- [C4] Cabinet Resolution No. (134) of 2025 on the AML/CFT implementing regulation, Article (25), as published in the CBUAE Rulebook. <https://rulebook.centralbank.ae/en/rulebook/article-25-13>
- [C5] CBUAE, *Regulation to Impose Financial Sanctions for Strict Liability Violations* (CBUAE/BSD/N/2022/1452), Article (8): Reporting Requirements. <https://rulebook.centralbank.ae/en/rulebook/article-8-reporting-requirements>
- [C6] CBUAE, *Establishment of an Ombudsman Unit for the United Arab Emirates Regulation* (N 1659/2023), Article 2. <https://rulebook.centralbank.ae/en/rulebook/article-2-establishment-ombudsman-unit>

CBUAE Rulebook pages were read on 12 December 2026 and show the live version.
