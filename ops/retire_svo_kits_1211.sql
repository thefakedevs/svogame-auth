-- One-time SvoCraft 1.21.1 transition. Run with psql -X -v ON_ERROR_STOP=1.
-- The default is a dry run. Use -v apply=on only after reviewing the aggregate counts.
-- Keep definitions referenced by past grants and case openings, never delete wallets or order history.
\set ON_ERROR_STOP on
\if :{?apply}
\else
\set apply off
\endif
BEGIN;
SET LOCAL lock_timeout='3s';
SET LOCAL statement_timeout='30s';
LOCK asset_definition, lootbox_definition, lootbox_drop_definition, user_stackable_asset,
     shop_product, shop_order, referral_campaign_reward, inventory_operation,
     lootbox_open_operation IN SHARE ROW EXCLUSIVE MODE;

CREATE TEMP TABLE retiring ON COMMIT DROP AS
SELECT id, key FROM asset_definition
WHERE key IN ('kit_antitank','kit_assault','kit_drone','kit_sniper','kit_support','kit_test')
  AND asset_kind='kit' AND ownership_model='stackable' AND NOT is_currency AND is_active;
CREATE TEMP TABLE paused_cases ON COMMIT DROP AS
SELECT a.id, a.key FROM asset_definition a JOIN lootbox_definition b ON b.asset_definition_id=a.id
WHERE a.key IN ('lootbox_test','lootbox_green_supply') AND a.asset_kind='lootbox'
  AND a.ownership_model='stackable' AND NOT a.is_currency AND b.is_active;
CREATE TEMP TABLE previous_stock ON COMMIT DROP AS
SELECT user_id,asset_definition_id,amount FROM user_stackable_asset;
DO $$
BEGIN
 IF (SELECT count(*) FROM retiring)<>6 OR (SELECT count(*) FROM paused_cases)<>2
   OR (SELECT count(*) FROM asset_definition WHERE asset_kind='kit' AND is_active)<>6
   OR EXISTS (SELECT FROM shop_order WHERE asset_definition_id IN (SELECT id FROM paused_cases UNION SELECT id FROM retiring)
                 AND status NOT IN ('fulfilled','payment_canceled'))
   OR EXISTS (SELECT FROM lootbox_drop_definition d JOIN lootbox_definition l ON l.id=d.lootbox_definition_id
              WHERE d.is_active AND l.asset_definition_id IN (SELECT id FROM paused_cases)
              AND d.reward_asset_definition_id NOT IN (SELECT id FROM retiring))
   OR EXISTS (SELECT FROM user_stackable_asset WHERE asset_definition_id IN (SELECT id FROM retiring) AND amount<0)
 THEN RAISE EXCEPTION 'Unexpected kit or case configuration, aborting'; END IF;
 IF (SELECT count(*) FROM previous_stock WHERE asset_definition_id IN (SELECT id FROM retiring))<>67
   OR (SELECT coalesce(sum(amount),0) FROM previous_stock WHERE asset_definition_id IN (SELECT id FROM retiring))<>1327
   OR (SELECT count(DISTINCT user_id) FROM previous_stock WHERE asset_definition_id IN (SELECT id FROM retiring))<>26
 THEN RAISE EXCEPTION 'Kit balances changed since review'; END IF;
END $$;

UPDATE lootbox_drop_definition SET is_active=false, updated_at=now()
WHERE is_active AND reward_asset_definition_id IN (SELECT id FROM retiring UNION SELECT id FROM paused_cases);
UPDATE lootbox_definition SET is_active=false, updated_at=now()
WHERE asset_definition_id IN (SELECT id FROM paused_cases);
UPDATE shop_product SET is_active=false, is_public=false, updated_at=now()
WHERE asset_definition_id IN (SELECT id FROM retiring UNION SELECT id FROM paused_cases);
DELETE FROM referral_campaign_reward WHERE asset_key IN (SELECT key FROM retiring UNION SELECT key FROM paused_cases);
UPDATE asset_definition SET is_active=false, is_public=false, is_user_purchasable=false, updated_at=now()
WHERE id IN (SELECT id FROM retiring UNION SELECT id FROM paused_cases);

-- Negative temporary IDs avoid consuming the production sequence during a dry run.
WITH removed AS (
 DELETE FROM user_stackable_asset WHERE asset_definition_id IN (SELECT id FROM retiring)
 RETURNING user_id, asset_definition_id, amount
)
INSERT INTO inventory_operation(id,user_id,asset_definition_id,ownership_model,operation_type,actor_kind,
    actor_service_name,delta_amount,new_amount,reason_code,reason_text,metadata)
SELECT CASE WHEN :'apply'::boolean THEN nextval(pg_get_serial_sequence('inventory_operation','id'))
            ELSE -row_number() OVER () END,
       user_id,asset_definition_id,'stackable','stackable_removed','system','svocraft',
       -amount,0,'legacy_kit_retired_1211','Legacy kits retired for SvoCraft 1.21.1','{}'
FROM removed WHERE amount>0;

DO $$
BEGIN
 IF EXISTS (SELECT FROM user_stackable_asset WHERE asset_definition_id IN (SELECT id FROM retiring))
    OR EXISTS (SELECT FROM previous_stock p FULL OUTER JOIN user_stackable_asset a USING (user_id,asset_definition_id)
               WHERE coalesce(p.asset_definition_id,a.asset_definition_id) NOT IN (SELECT id FROM retiring)
                 AND p.amount IS DISTINCT FROM a.amount)
    OR EXISTS (SELECT FROM previous_stock p WHERE p.asset_definition_id IN (SELECT id FROM retiring) AND p.amount>0
                AND NOT EXISTS (SELECT FROM inventory_operation i WHERE i.reason_code='legacy_kit_retired_1211'
                   AND i.user_id=p.user_id AND i.asset_definition_id=p.asset_definition_id
                   AND i.delta_amount=-p.amount AND i.new_amount=0))
    OR EXISTS (SELECT FROM lootbox_definition b WHERE b.is_active AND NOT EXISTS (
               SELECT FROM lootbox_drop_definition d JOIN asset_definition r ON r.id=d.reward_asset_definition_id
                WHERE d.lootbox_definition_id=b.id AND d.is_active AND d.weight>0 AND r.is_active))
    OR EXISTS (SELECT FROM referral_campaign_reward r JOIN asset_definition a ON a.key=r.asset_key
               WHERE NOT a.is_active)
 THEN RAISE EXCEPTION 'Stock, history or reward check failed'; END IF;
END $$;
SELECT 'removed', count(DISTINCT user_id),count(*),-sum(delta_amount)
FROM inventory_operation WHERE reason_code='legacy_kit_retired_1211';
SELECT a.key, b.is_active, (SELECT count(*) FROM lootbox_drop_definition d WHERE d.lootbox_definition_id=b.id AND d.is_active),
       (SELECT coalesce(sum(s.amount),0) FROM user_stackable_asset s WHERE s.asset_definition_id=a.id)
FROM lootbox_definition b JOIN asset_definition a ON b.asset_definition_id=a.id ORDER BY a.key;
\if :apply
COMMIT;
\echo 'applied'
\else
ROLLBACK;
\echo 'dry run rolled back'
\endif
