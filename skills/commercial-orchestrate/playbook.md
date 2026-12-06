# Alecto's commercial playbook

Alecto's position on each clause, for deals under the law of England and Wales. Every position
starts as a default for a UK software company that handles sensitive client data. A position
becomes Alecto's own once Tom confirms it on a real deal; it is then marked
"(confirmed <date>)". Change this file only with Tom's yes, as SKILL.md's "Learn the playbook"
says.

**How to rate a clause.** Each one is:

1. **Green:** matches our position, or is better for us. Accept.
2. **Amber:** worse than our position, but inside the fallback. Ask for our position; accept
   the fallback if we must, and get something for it.
3. **Red:** outside the fallback, or on the never-accept list. Push back. If the counterparty
   won't move, Tom decides, and a solicitor reviews any red Tom wants to accept.

A clause the playbook doesn't cover is amber until Tom rules on it.

## Never accept

These are red in every deal, whichever side we are on:

1. Uncapped liability for Alecto, other than what law won't let us cap (death or personal injury
   from negligence, fraud).
2. The counterparty may change the contract, its price or its terms by updating a web page,
   without notice and a right for us to leave.
3. Our data, or our clients' data, used to train AI models or for any purpose beyond providing
   the service.
4. Client personal data processed or stored outside the UK or the European Economic Area
   without a lawful transfer mechanism (an International Data Transfer Agreement or the UK
   Addendum to the EU Standard Contractual Clauses) and our consent.
5. No way to get our data back in a usable format when the contract ends.
6. An auto-renewal longer than 12 months, or a notice window longer than 90 days.
7. A governing law other than England and Wales, unless Tom agrees and a solicitor reviews it.

## Buying: Alecto is the customer

| Clause | Our position | Fallback | Red |
|---|---|---|---|
| Term | 12 months, or monthly for tools under £500 a month | Up to 3 years, for at least 15% off the 1-year price | Over 3 years, or a minimum commitment above the volume we use today |
| Renewal | No auto-renewal, or auto-renewal with a 30-day notice window and a reminder from the vendor | Notice window up to 60 days | See never accept |
| Price rises | Fixed for the term | Capped at the UK Consumer Prices Index (CPI) or 5% a year, whichever is lower, with 60 days' notice | Uncapped, or at the vendor's discretion |
| Payment | Monthly or quarterly in arrears, 30 days from invoice | Yearly in advance, if it saves at least 10% | Large up-front payments with no refund if the vendor ends the service |
| Liability cap: vendor | The greater of 12 months' fees and £1 million | 12 months' fees | Below 12 months' fees, or excludes the vendor's data breaches |
| Data protection super-cap | Uncapped for the vendor's breach of data protection or confidentiality | A separate cap of at least 3 times the yearly fees | Data breaches inside the general cap of 12 months' fees or less |
| Liability cap: Alecto | The same as the vendor's | — | Uncapped, or higher than the vendor's |
| Indemnities | The vendor covers third-party claims that the service infringes intellectual property, and its data protection breaches | Intellectual property only | Alecto indemnifies the vendor beyond our own misuse of the service |
| Data protection | UK GDPR Article 28 terms in full; breach notice within 48 hours; 30 days' notice of new sub-processors with a right to object or leave; data deleted or returned within 30 days of the end | Breach notice within 72 hours | No Article 28 terms; sub-processors changed without notice |
| AI and data use | The vendor uses our data only to provide the service. No model training. AI features can be switched off | Training on anonymised, aggregated usage data only | See never accept |
| Security | ISO 27001 or SOC 2 Type II, with the report shared; Cyber Essentials at least | Cyber Essentials Plus and a completed security questionnaire | No certification and no questionnaire for a tool that holds client data |
| Service levels | 99.9% uptime a month, with service credits and a right to leave after repeated failures | 99.5%, with credits | No service level for a tool clients depend on |
| Termination | For convenience on 90 days' notice; for breach on 30 days' notice | For breach only | No right to end the contract for the vendor's breach |
| Exit | Data exported in a standard format (CSV, JSON or the original files), with up to 30 days' help at the standard rates | Export only | See never accept |
| Changes to the service | No material reduction in function during the term | Notice of 90 days, and a right to leave with a pro-rata refund | Changed at will |
| Assignment | Neither side assigns without consent, except to a buyer of the whole business | — | The vendor may assign to anyone |
| Suspension | Only for non-payment after 30 days' notice, or a real security threat | — | At the vendor's discretion |
| Insurance | Professional indemnity and cyber cover of at least £1 million each | Cyber cover only | None, for a tool that holds client data |
| Publicity | No use of Alecto's name without written consent | — | — |

## Selling: Alecto is the supplier

When a customer's procurement and legal team reviews Alecto's contract, these are the positions
we hold. Make their job easy: answer fast, give reasons, and offer a call on what we can't
accept.

| Clause | Our position | Fallback | Red |
|---|---|---|---|
| Paper | Alecto's terms | The customer's terms, with our order form and data processing terms attached | — |
| Term | 12 months, auto-renewing with 60 days' notice | Rolling monthly after the first 12 months | — |
| Price rises | Up to CPI plus 3% a year, with 60 days' notice | CPI | Fixed for more than 3 years |
| Payment | Yearly or monthly in advance, 30 days from invoice | 45 days from invoice | Over 60 days, or payment on the customer's acceptance |
| Liability cap: Alecto | 12 months' fees | The greater of 12 months' fees and £500,000 | Uncapped; or above our insurance cover |
| Data protection super-cap | 2 times the yearly fees | 3 times the yearly fees, if our insurance covers it | Uncapped |
| Indemnities | Alecto covers third-party intellectual property claims about the service | — | Uncapped indemnities, or for the customer's own use of outputs |
| Service levels | 99.5% uptime a month, with service credits as the sole remedy for downtime | 99.9% | Credits above 25% of the monthly fee, or a right to damages on top |
| Audit | Once a year, on 30 days' notice, by questionnaire or our certifications first | An on-site audit at the customer's cost | Unlimited audits |
| Termination | For breach on 30 days' notice | For convenience after the first 12 months, on 90 days' notice | For convenience in the first year with a refund |
| Data | The customer owns its data. We process it as their processor under Article 28 | — | The customer owns Alecto's product or its improvements |
| Exit | Data exported in a standard format within 30 days of the end | Up to 30 days' help at our standard rates | Unlimited free help |

## Before signing anything

1. Every red is resolved, or accepted by Tom in the graph and reviewed by a solicitor.
2. The total cost over the full term, with rises, is inside the budget.
3. Every key date has a calendar event, 30 days before it bites.
4. The contract we sign is the version we reviewed: compare the signing copy line by line.
5. The person signing for the counterparty has the authority to sign.
