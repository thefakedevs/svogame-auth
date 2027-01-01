#!/bin/bash
set -euo pipefail

psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" \
  -v history_password="$STAGE6_HISTORY_PASSWORD" <<'SQL'
CREATE ROLE lb_history LOGIN PASSWORD :'history_password';
SQL

createdb -U "$POSTGRES_USER" stage6_history

psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d stage6_history <<'SQL'
CREATE ROLE lb_view_owner NOLOGIN;
CREATE TABLE public.libertybans_simple_history (
    id bigserial PRIMARY KEY,
    victim_type smallint NOT NULL,
    victim_uuid uuid NULL,
    type smallint NOT NULL,
    reason text NULL,
    "start" bigint NOT NULL,
    "end" bigint NOT NULL
);
CREATE TABLE public.libertybans_simple_active (
    id bigint PRIMARY KEY
);

INSERT INTO public.libertybans_simple_history
    (id, victim_type, victim_uuid, type, reason, "start", "end")
VALUES
    (1, 0, '20000000-0000-4000-8000-000000000001', 0, 'stage6 synthetic permanent ban', 1767225600, 0),
    (2, 0, '20000000-0000-4000-8000-000000000001', 1, 'stage6 synthetic expired mute', 1767225600, 1767312000),
    (3, 2, '20000000-0000-4000-8000-000000000002', 2, 'stage6 synthetic revoked warning', 1767225600, 4102444800),
    (4, 2, '20000000-0000-4000-8000-000000000002', 3, 'stage6 synthetic kick', 1767225600, 0),
    (5, 1, NULL, 0, 'IP-only row must stay hidden', 1767225600, 0),
    (6, 0, '20000000-0000-4000-8000-000000000099', 0, 'unrelated row', 1767225600, 0);
SELECT setval('public.libertybans_simple_history_id_seq', 6, true);
INSERT INTO public.libertybans_simple_active (id) VALUES (1);

GRANT USAGE ON SCHEMA public TO lb_view_owner;
GRANT SELECT ON public.libertybans_simple_history, public.libertybans_simple_active TO lb_view_owner;
CREATE SCHEMA reporting AUTHORIZATION lb_view_owner;
REVOKE ALL ON SCHEMA reporting FROM PUBLIC;
SET ROLE lb_view_owner;
CREATE VIEW reporting.player_history WITH (security_barrier = true) AS
SELECT h.victim_uuid AS player_uuid, h.id, h.type AS kind, h.reason,
       h."start" AS started, h."end" AS ends,
       EXISTS (SELECT 1 FROM public.libertybans_simple_active a WHERE a.id = h.id) AS active
FROM public.libertybans_simple_history h
WHERE h.victim_type IN (0, 2) AND h.victim_uuid IS NOT NULL;
RESET ROLE;

GRANT CONNECT ON DATABASE stage6_history TO lb_history;
GRANT USAGE ON SCHEMA reporting TO lb_history;
GRANT SELECT ON reporting.player_history TO lb_history;
REVOKE ALL ON public.libertybans_simple_history, public.libertybans_simple_active FROM lb_history;
ALTER ROLE lb_history SET default_transaction_read_only = on;
SQL
