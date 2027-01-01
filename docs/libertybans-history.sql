-- Run once as database administrator in the dedicated LibertyBans 1.2.0-M1 database.
-- lb_history is a separate LOGIN role with CONNECT and no write access.
BEGIN;
CREATE ROLE lb_view_owner NOLOGIN;
CREATE SCHEMA reporting AUTHORIZATION lb_view_owner;
REVOKE ALL ON SCHEMA reporting FROM PUBLIC;
GRANT USAGE ON SCHEMA public TO lb_view_owner;
GRANT SELECT ON public.libertybans_simple_history, public.libertybans_simple_active TO lb_view_owner;
SET LOCAL ROLE lb_view_owner;
CREATE VIEW reporting.player_history WITH (security_barrier = true) AS
SELECT h.victim_uuid AS player_uuid, h.id, h.type AS kind, h.reason,
       h."start" AS started, h."end" AS ends,
       EXISTS (SELECT 1 FROM public.libertybans_simple_active a WHERE a.id = h.id) AS active
FROM public.libertybans_simple_history h
WHERE h.victim_type IN (0, 2) AND h.victim_uuid IS NOT NULL;
GRANT USAGE ON SCHEMA reporting TO lb_history;
GRANT SELECT ON reporting.player_history TO lb_history;
COMMIT;
