# Automation threat model

## Trust boundaries

- The renderer and imported JSON are untrusted inputs. Tauri grants IPC to the local main window. Rust resolves the active workspace and validates every definition, parameter, credential reference, approval and connection scope.
- The approval fingerprint covers the definition, host profile settings, environment, ordered suite membership and verification rule versions. The executor compares the current approval before claiming a run, rechecks destination settings and validates the live PostgreSQL role. Verification uses the existing database-side read-only path and bound values. There is no executable script action. [OWASP authorization](https://cheatsheetseries.owasp.org/cheatsheets/Authorization_Cheat_Sheet.html) · [OWASP SQL injection prevention](https://cheatsheetseries.owasp.org/cheatsheets/SQL_Injection_Prevention_Cheat_Sheet.html)
- Database verification can generate sample keys in the existing verification history. Automation timelines store counts and references only. Explicit evidence summary steps use managed evidence storage with hashes and omit sampled keys. Report drafts require human review before finalization.
- AI drafts are on demand. The proposal assumes tool-free generation and validates the entire response, including allowed rule IDs and connection. Manual approval is required before an AI draft can execute. The incident explanation contains only an aggregate summary. [OWASP prompt injection prevention](https://cheatsheetseries.owasp.org/cheatsheets/LLM_Prompt_Injection_Prevention_Cheat_Sheet.html)
- The outbound worker restricts webhooks to public HTTPS, validates resolved addresses, pins them in the HTTP client, and disables redirects and default proxies. Delivery payloads have a fixed safe shape. Opt-in bearer authentication uses the local credential store. [OWASP SSRF prevention](https://cheatsheetseries.owasp.org/cheatsheets/Server_Side_Request_Forgery_Prevention_Cheat_Sheet.html)

## Verification and remaining risks

| Review item | Control | Verification |
| --- | --- | --- |
| Unauthorized and stale approvals | Version and scope checks in the SQLite execution claim | Real PostgreSQL workflow checks blocked unapproved and edited-rule runs |
| Duplicated schedule ticks | Schedule advancement and unique run claim share one transaction | Concurrent synthetic ticks produce one run per occurrence |
| Malicious import | Tagged Rust schema with reject-unknown and forward-reference validation | Tests reject arbitrary actions and cycles |
| Webhook local address access | DNS result checks, address pinning, HTTPS and redirect policy | Unit checks for restricted IPv4/IPv6 and URL forms. Delivery against a live hosted receiver remains unverified |
| Interrupted work | Single-instance file lock, interrupted run recovery, cancellation flags and server deadlines | Scheduler and worker regression tests. Power-loss and OS tray handling require platform verification |

Local host administrators can read or manipulate the local workspace. PostgreSQL grants and security-definer objects remain the responsibility of the database administrator. Run history and evidence currently have hard caps. Strict least-privilege grant auditing and installer verification remain open.

## Expanded execution controls

- Approved record queries reuse the PostgreSQL comparison adapter. The SQL uses reserved built-in operations, safely quoted identifiers, a bound key parameter, bounded projections and a database-side read-only transaction. Imported definitions cannot supply SQL or database functions. Role grants, database schema ownership, and database-managed policies remain part of the trust boundary.
- Record evidence can include only columns from its approved read. Masking is applied before serialization, and the matching key is excluded from evidence. A separate snapshot or bookmark step explicitly authorizes storing identifiers. Evidence expiry checks finding, report, and derivation references while holding the write transaction.
- Workspace limits are checked at the SQLite claim and evidence write. Only independent read steps retry transient database failures automatically. A user retry creates a separate read-only execution and records the original playbook version. Incident creation, notes, snapshots and evidence have stable run-scoped identities wherever the workflow creates them.
- Signed webhooks bind the exact request bytes and delivery ID to a timestamp. Changing the destination or authentication method requires explicitly replacing or clearing the secret. Signature tests use an independent known vector. The live receiver remains a release verification item. [OWASP SSRF prevention](https://cheatsheetseries.owasp.org/cheatsheets/Server_Side_Request_Forgery_Prevention_Cheat_Sheet.html) · [OWASP secrets management](https://cheatsheetseries.owasp.org/cheatsheets/Secrets_Management_Cheat_Sheet.html)
- An approved AI review step still requires provider consent for the current revision and sends aggregate values only. Imported definitions must be reviewed to confirm provider IDs, scopes and destinations. Human review remains required for AI-generated hypotheses and summaries. [OWASP prompt injection prevention](https://cheatsheetseries.owasp.org/cheatsheets/LLM_Prompt_Injection_Prevention_Cheat_Sheet.html)
