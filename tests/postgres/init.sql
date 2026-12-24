-- Synthetic fixtures for RowBeacon PostgreSQL integration tests.
-- Never run this against a database that holds real data.
-- All names, emails and references are synthetic.

CREATE EXTENSION IF NOT EXISTS citext WITH SCHEMA public;
CREATE SCHEMA IF NOT EXISTS analytics;

CREATE TABLE IF NOT EXISTS public.customers (
    id          BIGSERIAL PRIMARY KEY,
    name        TEXT        NOT NULL,
    email       TEXT        NOT NULL UNIQUE,
    country     TEXT        NOT NULL DEFAULT 'ZA',
    phone       TEXT,
    notes       TEXT,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT customers_name_not_blank CHECK (length(trim(name)) > 0)
);

CREATE TABLE IF NOT EXISTS public.orders (
    id           BIGSERIAL PRIMARY KEY,
    customer_id  BIGINT      NOT NULL REFERENCES public.customers (id) ON DELETE CASCADE,
    order_number TEXT        NOT NULL UNIQUE,
    total_cents  INTEGER     NOT NULL CHECK (total_cents >= 0),
    status       TEXT        NOT NULL DEFAULT 'pending'
                             CHECK (status IN ('pending', 'paid', 'shipped', 'cancelled', 'refunded')),
    ordered_at   TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS orders_customer_id_idx ON public.orders (customer_id);
CREATE INDEX IF NOT EXISTS orders_status_ordered_at_idx ON public.orders (status, ordered_at DESC);

CREATE TABLE IF NOT EXISTS public.invoices (
    id             BIGSERIAL PRIMARY KEY,
    order_id       BIGINT      NOT NULL REFERENCES public.orders (id) ON DELETE CASCADE,
    invoice_number TEXT        NOT NULL UNIQUE,
    amount_cents   INTEGER     NOT NULL CHECK (amount_cents >= 0),
    paid_cents     INTEGER     NOT NULL DEFAULT 0 CHECK (paid_cents >= 0),
    status         TEXT        NOT NULL DEFAULT 'open'
                               CHECK (status IN ('open', 'partial', 'paid', 'void', 'overdue')),
    issued_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    due_at         TIMESTAMPTZ NOT NULL DEFAULT now() + interval '30 days'
);

CREATE INDEX IF NOT EXISTS invoices_order_id_idx ON public.invoices (order_id);

CREATE TABLE IF NOT EXISTS public.payments (
    id                BIGSERIAL PRIMARY KEY,
    invoice_id        BIGINT      NOT NULL REFERENCES public.invoices (id) ON DELETE CASCADE,
    payment_reference TEXT        NOT NULL,
    amount_cents      INTEGER     NOT NULL CHECK (amount_cents > 0),
    status            TEXT        NOT NULL DEFAULT 'pending'
                                  CHECK (status IN ('pending', 'settled', 'failed', 'refunded')),
    paid_at           TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- Deliberately not unique: duplicate payment references are a test scenario.
CREATE INDEX IF NOT EXISTS payments_reference_idx ON public.payments (payment_reference);
CREATE INDEX IF NOT EXISTS payments_invoice_id_idx ON public.payments (invoice_id);

CREATE TABLE IF NOT EXISTS public.payment_transactions (
    id               BIGSERIAL PRIMARY KEY,
    payment_id       BIGINT      NOT NULL REFERENCES public.payments (id) ON DELETE CASCADE,
    transaction_code TEXT        NOT NULL,
    amount_cents     INTEGER     NOT NULL,
    status           TEXT        NOT NULL CHECK (status IN ('succeeded', 'failed', 'reversed')),
    failure_reason   TEXT,
    occurred_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS payment_transactions_payment_id_idx
    ON public.payment_transactions (payment_id);

CREATE TABLE IF NOT EXISTS public.support_tickets (
    id          BIGSERIAL PRIMARY KEY,
    customer_id BIGINT      REFERENCES public.customers (id) ON DELETE SET NULL,
    subject     TEXT        NOT NULL,
    priority    TEXT        NOT NULL DEFAULT 'normal'
                            CHECK (priority IN ('low', 'normal', 'high', 'urgent')),
    status      TEXT        NOT NULL DEFAULT 'open'
                            CHECK (status IN ('open', 'pending', 'resolved', 'closed')),
    opened_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    resolved_at TIMESTAMPTZ
);

CREATE INDEX IF NOT EXISTS support_tickets_customer_id_idx ON public.support_tickets (customer_id);

CREATE TABLE IF NOT EXISTS public.data_types_demo (
    id            BIGINT PRIMARY KEY,
    big_number    BIGINT,
    exact_decimal NUMERIC(38, 10),
    ratio         DOUBLE PRECISION,
    flag          BOOLEAN,
    uid           UUID,
    payload       JSONB,
    raw_bytes     BYTEA,
    happened_at   TIMESTAMPTZ,
    local_time    TIMESTAMP,
    day           DATE,
    clock_time    TIME,
    long_text     TEXT
);

CREATE TABLE IF NOT EXISTS public.audit_log (
    id         BIGSERIAL PRIMARY KEY,
    message    TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE SEQUENCE IF NOT EXISTS analytics.ticket_number_seq START 1000;

CREATE OR REPLACE VIEW public.customer_order_summary AS
SELECT
    c.id AS customer_id,
    c.name AS customer_name,
    c.email,
    count(o.id) AS order_count,
    coalesce(sum(o.total_cents), 0) AS total_order_cents
FROM public.customers c
LEFT JOIN public.orders o ON o.customer_id = c.id
GROUP BY c.id, c.name, c.email;

CREATE OR REPLACE FUNCTION public.order_total(p_customer_id BIGINT)
RETURNS NUMERIC
LANGUAGE sql
STABLE
AS $$
    SELECT coalesce(sum(total_cents), 0)::numeric
    FROM public.orders
    WHERE customer_id = p_customer_id;
$$;

CREATE OR REPLACE PROCEDURE public.record_audit(p_message TEXT)
LANGUAGE plpgsql
AS $$
BEGIN
    INSERT INTO public.audit_log (message) VALUES (p_message);
END;
$$;

INSERT INTO public.customers (name, email, country, phone, notes)
VALUES
    ('Ada Lovelace', 'ada@example.test', 'GB', '+44-0000-000001', 'Complete synthetic record'),
    ('Grace Hopper', 'grace@example.test', 'US', '+1-555-0100', NULL),
    ('Alan Turing', 'alan@example.test', 'GB', NULL, 'Incomplete synthetic record: phone missing'),
    ('Katherine Johnson', 'katherine@example.test', 'US', '+1-555-0101', NULL)
ON CONFLICT (email) DO NOTHING;

INSERT INTO public.orders (customer_id, order_number, total_cents, status, ordered_at)
SELECT
    c.id,
    'SYN-ORD-' || lpad(series::text, 5, '0'),
    CASE WHEN series % 7 = 0 THEN 0 ELSE 5000 + (series * 137) % 200000 END,
    CASE
        WHEN series % 11 = 0 THEN 'refunded'
        WHEN series % 5 = 0 THEN 'cancelled'
        WHEN series % 3 = 0 THEN 'shipped'
        WHEN series % 2 = 0 THEN 'paid'
        ELSE 'pending'
    END,
    timestamptz '2026-01-01 00:00:00+00' + (series || ' hours')::interval
FROM generate_series(1, 1500) AS series
CROSS JOIN LATERAL (
    SELECT id FROM public.customers ORDER BY id LIMIT 1 OFFSET (series % 4)
) c
ON CONFLICT (order_number) DO NOTHING;

INSERT INTO public.invoices (order_id, invoice_number, amount_cents, paid_cents, status, issued_at, due_at)
SELECT
    o.id,
    'SYN-INV-' || lpad((o.id % 1200)::text, 5, '0'),
    o.total_cents,
    -- Deliberate invoice balance mismatches (paid more or less than invoice).
    CASE
        WHEN o.id % 13 = 0 THEN o.total_cents
        WHEN o.id % 17 = 0 THEN greatest(o.total_cents - 1500, 0)
        WHEN o.id % 19 = 0 THEN o.total_cents + 2500
        ELSE 0
    END,
    CASE
        WHEN o.id % 13 = 0 THEN 'paid'
        WHEN o.id % 17 = 0 THEN 'partial'
        WHEN o.id % 19 = 0 THEN 'paid'
        ELSE 'open'
    END,
    o.ordered_at,
    o.ordered_at + interval '30 days'
FROM public.orders o
WHERE o.id <= 900
ON CONFLICT (invoice_number) DO NOTHING;

INSERT INTO public.payments (invoice_id, payment_reference, amount_cents, status)
SELECT
    i.id,
    -- Duplicate payment references on purpose.
    CASE WHEN i.id % 9 = 0 THEN 'SYN-PAY-DUP-001' ELSE 'SYN-PAY-' || lpad(i.id::text, 5, '0') END,
    CASE WHEN i.id % 19 = 0 THEN 0 + 100 ELSE greatest(i.paid_cents, 100) END,
    CASE
        WHEN i.id % 10 = 0 THEN 'failed'
        WHEN i.id % 4 = 0 THEN 'pending'
        ELSE 'settled'
    END
FROM public.invoices i
WHERE i.id <= 600
ON CONFLICT DO NOTHING;

INSERT INTO public.payment_transactions (payment_id, transaction_code, amount_cents, status, failure_reason)
SELECT
    p.id,
    'SYN-TXN-' || lpad(p.id::text, 5, '0') || '-' || tx,
    CASE WHEN tx = 2 THEN p.amount_cents ELSE greatest(p.amount_cents, 100) END,
    CASE WHEN p.id % 10 = 0 AND tx = 2 THEN 'failed' ELSE 'succeeded' END,
    CASE WHEN p.id % 10 = 0 AND tx = 2 THEN 'Synthetic issuer decline' ELSE NULL END
FROM public.payments p
CROSS JOIN (VALUES (1), (2)) AS t(tx)
WHERE p.id <= 300
ON CONFLICT DO NOTHING;

INSERT INTO public.support_tickets (customer_id, subject, priority, status, opened_at, resolved_at)
VALUES
    (1, 'Payment appears twice on invoice', 'high', 'open', '2026-03-01T10:00:00Z', NULL),
    (2, 'Question about invoice total', 'normal', 'resolved', '2026-03-02T11:30:00Z', '2026-03-03T09:00:00Z'),
    (NULL, 'Unknown caller follow-up', 'low', 'closed', '2026-03-04T08:15:00Z', '2026-03-04T16:00:00Z'),
    (3, 'Failed payment transaction', 'urgent', 'pending', '2026-03-05T14:45:00Z', NULL)
ON CONFLICT DO NOTHING;

INSERT INTO public.data_types_demo (
    id, big_number, exact_decimal, ratio, flag, uid, payload, raw_bytes,
    happened_at, local_time, day, clock_time, long_text
) VALUES
    (
        1,
        9007199254740993,
        123456789012345678901234.1234567890,
        0.125,
        TRUE,
        '11111111-1111-4111-8111-111111111111'::uuid,
        '{"kind":"synthetic","nested":{"count":2,"tags":["a","b"]}}'::jsonb,
        decode('00ff10ab', 'hex'),
        '2026-03-01T10:15:30.123456+02:00',
        '2026-03-01 10:15:30',
        '2026-03-01',
        '10:15:30',
        repeat('Synthetic large text ', 4000)
    ),
    (
        2,
        NULL,
        -99999999999999999999.0000000001,
        NULL,
        FALSE,
        '22222222-2222-4222-8222-222222222222'::uuid,
        'null'::jsonb,
        NULL,
        NULL,
        NULL,
        NULL,
        NULL,
        NULL
    )
ON CONFLICT (id) DO NOTHING;

CREATE MATERIALIZED VIEW IF NOT EXISTS analytics.customer_totals AS
SELECT
    customer_id,
    count(*)::bigint AS order_count,
    sum(total_cents)::numeric AS total_cents
FROM public.orders
GROUP BY customer_id;

CREATE UNIQUE INDEX IF NOT EXISTS customer_totals_customer_id_idx
    ON analytics.customer_totals (customer_id);

CREATE TABLE IF NOT EXISTS analytics.events (
    id          BIGSERIAL PRIMARY KEY,
    event_name  TEXT        NOT NULL,
    payload     JSONB       NOT NULL DEFAULT '{}'::jsonb,
    received_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

INSERT INTO analytics.events (event_name, payload)
SELECT 'app_opened', jsonb_build_object('source', 'synthetic', 'n', series)
FROM generate_series(1, 100) AS series
ON CONFLICT DO NOTHING;

-- Least-privilege read-only role used by read-only enforcement tests.
DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'rowbeacon_readonly') THEN
        CREATE ROLE rowbeacon_readonly LOGIN PASSWORD 'rowbeacon_readonly';
    END IF;
END
$$;

GRANT CONNECT ON DATABASE rowbeacon_test TO rowbeacon_readonly;
GRANT USAGE ON SCHEMA public, analytics TO rowbeacon_readonly;
GRANT SELECT ON ALL TABLES IN SCHEMA public, analytics TO rowbeacon_readonly;
ALTER DEFAULT PRIVILEGES IN SCHEMA public GRANT SELECT ON TABLES TO rowbeacon_readonly;
ALTER DEFAULT PRIVILEGES IN SCHEMA analytics GRANT SELECT ON TABLES TO rowbeacon_readonly;

-- Deterministic paging and performance fixture. Independent of demo records.
CREATE TABLE IF NOT EXISTS analytics.paging_fixture (
    id integer PRIMARY KEY,
    category integer NOT NULL,
    payload text NOT NULL
);
INSERT INTO analytics.paging_fixture (id, category, payload)
SELECT id, id % 50, repeat(md5(id::text), 4)
FROM generate_series(1, 100000) AS rows(id)
ON CONFLICT (id) DO NOTHING;
CREATE INDEX IF NOT EXISTS paging_fixture_category_id ON analytics.paging_fixture (category, id);
ANALYZE analytics.paging_fixture;

CREATE SCHEMA IF NOT EXISTS investigation_demo;
CREATE TABLE IF NOT EXISTS investigation_demo.order_items (
    order_id bigint REFERENCES public.orders(id),
    line_no integer,
    label text NOT NULL,
    PRIMARY KEY (order_id, line_no)
);
CREATE TABLE IF NOT EXISTS investigation_demo.item_reviews (
    id bigint PRIMARY KEY,
    order_id bigint NOT NULL,
    line_no integer NOT NULL,
    reviewer_id bigint NOT NULL REFERENCES public.customers(id),
    FOREIGN KEY (order_id, line_no) REFERENCES investigation_demo.order_items(order_id, line_no)
);
CREATE TABLE IF NOT EXISTS investigation_demo.handoffs (
    id bigint PRIMARY KEY,
    previous_id bigint REFERENCES investigation_demo.handoffs(id),
    next_id bigint REFERENCES investigation_demo.handoffs(id)
);
CREATE TABLE IF NOT EXISTS investigation_demo.reconciliation (
    id bigint PRIMARY KEY,
    customer_id bigint REFERENCES public.customers(id),
    order_id bigint REFERENCES public.orders(id),
    payment_reference text NOT NULL,
    expected_cents integer NOT NULL,
    recorded_cents integer NOT NULL,
    occurred_at timestamptz NOT NULL
);
CREATE TABLE IF NOT EXISTS investigation_demo.registrations (
    id bigint PRIMARY KEY,
    email text NOT NULL UNIQUE,
    onboarding_completed_at timestamptz
);

INSERT INTO investigation_demo.order_items
SELECT id, 1, 'Synthetic order item' FROM public.orders ORDER BY id LIMIT 1
ON CONFLICT DO NOTHING;
INSERT INTO investigation_demo.item_reviews
SELECT 1, i.order_id, i.line_no, o.customer_id
FROM investigation_demo.order_items i JOIN public.orders o ON o.id = i.order_id ORDER BY i.order_id LIMIT 1
ON CONFLICT DO NOTHING;
INSERT INTO investigation_demo.handoffs(id) VALUES(1),(2) ON CONFLICT DO NOTHING;
UPDATE investigation_demo.handoffs SET previous_id=2,next_id=2 WHERE id=1;
UPDATE investigation_demo.handoffs SET previous_id=1,next_id=1 WHERE id=2;
INSERT INTO investigation_demo.reconciliation VALUES
  (1,(SELECT min(id) FROM public.customers),NULL,'INVESTIGATION-MISSING-ORDER',4200,4200,'2026-01-01T16:30:00+02:00'),
  (2,(SELECT min(id) FROM public.customers),(SELECT min(id) FROM public.orders),'INVESTIGATION-BALANCE',9000,6000,'2026-01-01T18:00:00+02:00')
ON CONFLICT DO NOTHING;
INSERT INTO investigation_demo.registrations VALUES(1,'incomplete@example.test',NULL) ON CONFLICT DO NOTHING;

GRANT USAGE ON SCHEMA investigation_demo TO rowbeacon_readonly;
GRANT SELECT ON ALL TABLES IN SCHEMA investigation_demo TO rowbeacon_readonly;

CREATE TABLE IF NOT EXISTS investigation_demo.verification_invoices (
    id bigint PRIMARY KEY,
    total_cents numeric NOT NULL,
    balance_cents numeric NOT NULL
);
CREATE TABLE IF NOT EXISTS investigation_demo.verification_payments (
    id bigint PRIMARY KEY,
    invoice_id bigint NOT NULL REFERENCES investigation_demo.verification_invoices(id),
    amount_cents numeric NOT NULL,
    status text NOT NULL
);
INSERT INTO investigation_demo.verification_invoices VALUES (1, 150000.01, 20000.01), (2, 9000, 3000) ON CONFLICT DO NOTHING;
INSERT INTO investigation_demo.verification_payments VALUES
    (1, 1, 100000, 'settled'), (2, 1, 30000, 'failed'), (3, 2, 6000, 'settled')
ON CONFLICT DO NOTHING;
GRANT SELECT ON investigation_demo.verification_invoices, investigation_demo.verification_payments TO rowbeacon_readonly;

-- Deterministic numeric, zero-variance and status distribution scenarios for
-- explainable anomaly detection.
CREATE TABLE IF NOT EXISTS analytics.anomaly_metrics (
    id              bigint PRIMARY KEY,
    metric          numeric NOT NULL,
    constant_metric numeric NOT NULL,
    status          text    NOT NULL,
    changed_at      timestamptz NOT NULL
);
INSERT INTO analytics.anomaly_metrics (id, metric, constant_metric, status, changed_at)
SELECT series,
       CASE WHEN series = 40 THEN 10000 ELSE 10 + series END,
       5,
       CASE WHEN series % 10 = 0 THEN 'legacy' ELSE 'active' END,
       timestamptz '2026-02-01 00:00:00+00' + (series || ' hours')::interval
FROM generate_series(1, 40) AS series
ON CONFLICT (id) DO NOTHING;
GRANT SELECT ON analytics.anomaly_metrics TO rowbeacon_readonly;

CREATE TABLE analytics.review_statuses (
    id integer PRIMARY KEY,
    precise_metric bigint NOT NULL,
    status text NOT NULL
);
INSERT INTO analytics.review_statuses
SELECT id, 18014398509481984 + id % 3,
       CASE WHEN id=201 THEN 'expected'
            WHEN id IN (1,2) THEN '!' || repeat('x', 4096)
            ELSE ((id-1)/2)::text END
FROM generate_series(1,201) AS id;
GRANT SELECT ON analytics.review_statuses TO rowbeacon_readonly;

CREATE TABLE analytics.review_numeric_precision (
    id integer PRIMARY KEY,
    quartile numeric,
    midpoint numeric,
    invalid numeric
);
INSERT INTO analytics.review_numeric_precision VALUES
    (1, 1000000000000000000000000, 1000000000000000000000000, 1),
    (2, 1000000000000000000000001, 1000000000000000000000001, 2),
    (3, 1000000000000000000000001, 1000000000000000000000002, 100),
    (4, NULL, 1000000000000000000000003, 'NaN');
GRANT SELECT ON analytics.review_numeric_precision TO rowbeacon_readonly;
