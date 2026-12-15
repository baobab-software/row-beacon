-- Synthetic fixtures for RowBeacon PostgreSQL integration tests.
-- Never run this against a database that holds real data.

CREATE SCHEMA IF NOT EXISTS analytics;

CREATE TABLE IF NOT EXISTS public.customers (
    id          BIGSERIAL PRIMARY KEY,
    name        TEXT        NOT NULL,
    email       TEXT        NOT NULL UNIQUE,
    country     TEXT        NOT NULL DEFAULT 'ZA',
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS public.orders (
    id          BIGSERIAL PRIMARY KEY,
    customer_id BIGINT      NOT NULL REFERENCES public.customers (id) ON DELETE CASCADE,
    total_cents INTEGER     NOT NULL CHECK (total_cents >= 0),
    status      TEXT        NOT NULL DEFAULT 'pending',
    ordered_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS orders_customer_id_idx ON public.orders (customer_id);

CREATE TABLE IF NOT EXISTS analytics.events (
    id          BIGSERIAL PRIMARY KEY,
    event_name  TEXT        NOT NULL,
    payload     JSONB       NOT NULL DEFAULT '{}'::jsonb,
    received_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

INSERT INTO public.customers (name, email, country)
VALUES
    ('Ada Lovelace', 'ada@example.test', 'GB'),
    ('Grace Hopper', 'grace@example.test', 'US'),
    ('Alan Turing', 'alan@example.test', 'GB')
ON CONFLICT (email) DO NOTHING;

INSERT INTO public.orders (customer_id, total_cents, status)
SELECT id, 129900, 'paid'
FROM public.customers
WHERE email = 'ada@example.test'
ON CONFLICT DO NOTHING;

INSERT INTO analytics.events (event_name, payload)
VALUES ('app_opened', '{"source":"synthetic"}')
ON CONFLICT DO NOTHING;
