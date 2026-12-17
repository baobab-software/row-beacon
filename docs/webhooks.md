# Automation webhooks

In **Automation → Notifications → Notification preferences and webhooks**, enter an HTTPS endpoint on port 443, select event types, optionally supply a bearer token, and explicitly enable delivery. **Test saved endpoint** queues a synthetic `webhook.test` event for the saved destination. **Refresh deliveries** shows status, attempt count and any HTTP status received.

Payloads contain event type, timestamp, severity, and local run or incident IDs where available. Requests include a stable `Idempotency-Key`. Receivers should use it to deduplicate retries. HTTP 429 and server errors can retry twice with a backoff. A change to the configuration supersedes queued deliveries from the previous revision. A new destination requires replacing or clearing a saved token.

URLs require a public domain with a public DNS answer. The application pins checked addresses for each request, disables redirects and implicit proxies, and bounds DNS and delivery time. The bearer token is stored through the system credential service. Use a trusted HTTPS receiver. Webhook authentication supports bearer tokens and HMAC-SHA256 signing. Domain ownership verification remains future work.

## Signature verification

Choose **HMAC-SHA256 signature** and enter a signing secret of at least 32 characters. The webhook sends `X-RowBeacon-Timestamp` as Unix seconds, `Idempotency-Key` as a stable delivery ID, and `X-RowBeacon-Signature` as `sha256=<hex>`. Compute the HMAC over the UTF-8 timestamp, a dot, the delivery ID, a dot, and the exact received body bytes. Compare the signature in constant time, check the timestamp against a short clock-skew window, then deduplicate using the delivery ID. A retry preserves the delivery ID and is signed with a fresh timestamp.
