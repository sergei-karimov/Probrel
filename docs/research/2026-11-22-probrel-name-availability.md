# Probrel name availability check

**Report date:** 2026-11-23  
**Automated checks timestamp:** 2026-11-23T20:10:17Z  
**Status:** **GO FOR IMPLEMENTATION — incomplete trademark risk explicitly accepted**

This is a technical collision check, not a legal opinion or trademark
clearance. No account, package, domain, extension, or trademark was registered
or reserved by these checks.

## Blocking rule

The stage-1 specification blocks publication when an active language/compiler
uses the name, a software trademark conflicts in the same field, or both key
package names (`probrel` on crates.io and PyPI) cannot be obtained. An official
trademark database result that cannot be verified is `inconclusive` and must be
resolved manually before implementation continues.

## Results

### Exact web search — clear

- Timestamp: 2026-11-23T20:08Z.
- Queries: `"Probrel"`; `"Probrel" "programming language"`.
- URLs:
  - <https://www.google.com/search?q=%22Probrel%22>
  - <https://www.google.com/search?q=%22Probrel%22+%22programming+language%22>
- Evidence: results were unrelated abbreviations/variables, retail typos, and an
  academic supplemental document using lowercase `probrel` as an implementation
  label. No active language, compiler, runtime, or package project named Probrel
  appeared. The programming-language query returned ProbLog and other similarly
  named projects, not Probrel.
- Result: `clear` for the technical active-language/compiler blocker.

### GitHub repositories — clear

- Timestamp: 2026-11-23T20:10:17Z.
- Query: `probrel in:name`.
- URL: <https://api.github.com/search/repositories?q=probrel+in%3Aname&per_page=10>
- Evidence: GitHub Search API returned `total_count: 0`.
- Result: `clear`.

### crates.io — clear

- Timestamp: 2026-11-23T20:10:17Z.
- Query: `probrel` (covers exact name and the `probrel-*` prefix).
- URL: <https://crates.io/api/v1/crates?page=1&per_page=10&q=probrel>
- Evidence: crates.io API returned `meta.total: 0`.
- Result: `clear`; the search found neither `probrel` nor a `probrel-*` crate.
  Availability is not a reservation and can change before publication.

### PyPI — clear

- Timestamp: 2026-11-23T20:10Z.
- Query: exact project `probrel`.
- URL: <https://pypi.org/pypi/probrel/json>
- Evidence: the official JSON project endpoint returned HTTP 404.
- Result: `clear` for the exact distribution name. This is not a reservation and
  can change before publication.

### npm — clear

- Timestamp: 2026-11-23T20:11Z.
- Query: `probrel`.
- URL: <https://registry.npmjs.org/-/v1/search?text=probrel&size=20>
- Evidence: npm registry search returned `total: 0`.
- Result: `clear`.

### Open VSX — clear for the exact name

- Timestamp: 2026-11-23T20:11Z.
- Query: `probrel`.
- URL: <https://open-vsx.org/api/-/search?query=probrel&size=20>
- Evidence: the API returned fuzzy results for words such as `probe`, `problem`,
  and `proactive`; none had namespace or extension name `probrel`.
- Result: `clear` for the exact extension/name; fuzzy result count is not treated
  as a collision.

### VS Code Marketplace — clear

- Timestamp: 2026-11-23T20:12Z.
- Query: `probrel` using filter type 10 in the official Extension Gallery API.
- URL: <https://marketplace.visualstudio.com/_apis/public/gallery/extensionquery>
- Request: POST with criterion `{ "filterType": 10, "value": "probrel" }`,
  page 1, page size 100.
- Evidence: the official API returned zero extensions.
- Result: `clear`.

### EUIPO / TMview — inconclusive

- Timestamp: 2026-11-23T20:14Z.
- Query: exact word mark `Probrel`, with software-related Nice classes 9 and 42
  to be reviewed if any hit is returned.
- URLs:
  - <https://www.tmdn.org/tmview/#/tmview/results?page=1&pageSize=30&criteria=C&basicSearch=probrel>
  - <https://www.euipo.europa.eu/en/help-centre/searches/faq-esearch-plus>
- Evidence: the official page is a client-side application and no verified result
  set was available through the text/browser access in this run. Search-engine
  queries restricted to EUIPO/TMview returned no indexed `Probrel` result, but
  absence from a web index is not registry evidence.
- Result: `inconclusive`. A person must run the exact search in TMview/eSearch,
  inspect live and pending marks, and record any classes 9/42 results.

### USPTO — inconclusive

- Timestamp: 2026-11-23T20:15Z.
- Query: `CM:probrel` and, if empty, `CM:/.*probrel.*/`; software-related goods
  and services in classes 9 and 42 must be reviewed for any hit.
- URLs:
  - <https://tmsearch.uspto.gov/search/search-results?query=CM%3Aprobrel&page=1>
  - <https://www.uspto.gov/trademarks/search/federal-trademark-searching>
- Evidence: the official application and its configuration loaded, but the search
  result is produced by a client-side service and could not be verified through
  the available browser host. The USPTO guidance confirms that `CM:` is the
  combined-mark exact/expanded search field. A web-index query returned no
  `Probrel` result, which is not a substitute for the federal register.
- Result: `inconclusive`. A person must run both queries in Trademark Search and
  record live/pending class 9/42 hits.

### WIPO Global Brand Database — inconclusive

- Timestamp: 2026-11-23T20:16Z.
- Query: brand name `Probrel`; software-related classes 9 and 42 must be reviewed
  for any hit.
- URLs:
  - <https://branddb.wipo.int/en/quicksearch/results?by=brandName&v=probrel>
  - <https://www.wipo.int/en/web/global-brand-database/faqs_branddb>
- Evidence: the official result page required an ALTCHA CAPTCHA. WIPO's official
  FAQ states that automated querying of the database is prohibited, so this run
  did not attempt to bypass or automate the challenge. A web-index query returned
  no `Probrel` result, which is not registry evidence.
- Result: `inconclusive`. A person must complete the official interactive search
  and record Madrid/national/regional results in classes 9 and 42.

### Domains — clear, informational only

- Timestamp: 2026-11-23T20:12Z.
- Queries: `probrel.com`, `probrel.org`, `probrel.dev`.
- URL pattern: `https://rdap.org/domain/<domain>`.
- Evidence: RDAP returned HTTP 404 for all three names.
- Result: `clear` at the recorded instant. Domain availability is not required for
  release, is not a reservation, and can change at any time.

## Decision

Package names, extension marketplaces, repository search, web search, and the
three checked domains show no collision. The two key package names appear
available at the recorded instant.

EUIPO/TMview, USPTO, and WIPO official result sets remain `inconclusive`. Per
the original blocking rule, implementation stopped and the evidence was returned
to the project owner. On 2026-11-23T21:05:56Z the project owner explicitly
accepted the risk of the incomplete trademark checks and directed implementation
to continue.

The overall result is therefore **GO FOR IMPLEMENTATION WITH ACCEPTED RISK**.
This override is not trademark clearance and does not change the recommendation
that a person perform those three interactive searches and either:

1. records `clear` with search timestamp and class 9/42 evidence; or
2. records a collision and returns the name decision to the user.

