-- Operational references only. No contacts, names, amounts or provider payloads.
SELECT COALESCE(json_agg(a ORDER BY a.at DESC),'[]')::text FROM (
    (SELECT 'whatsapp' AS kind,'confirmation' AS operation,shift_id AS reference,
            requested_at AS at,state,NULL::boolean AS sandbox,NULL::text AS month,false AS refresh
       FROM shift_confirmations WHERE $1 AND requested_at IS NOT NULL ORDER BY requested_at DESC LIMIT 100)
    UNION ALL
    (SELECT 'whatsapp','presence',shift_id,requested_at,delivery,NULL,NULL,false
       FROM presence_requests WHERE $2 ORDER BY requested_at DESC LIMIT 100)
    UNION ALL
    (SELECT 'whatsapp','alert',shift_id,reserved_at,state,NULL,NULL,false
       FROM whatsapp_alert_attempts WHERE $3 ORDER BY reserved_at DESC LIMIT 100)
    UNION ALL
    (SELECT 'asaas',e.kind,e.charge_id,e.created_at,e.result,e.sandbox,NULL,
            CASE WHEN e.kind='invoice' THEN n.external_id IS NOT NULL ELSE c.bank_payment_id IS NOT NULL END
       FROM billing_events e JOIN charges c ON c.id=e.charge_id LEFT JOIN service_invoices n ON n.charge_id=e.charge_id
       WHERE $4 ORDER BY e.created_at DESC LIMIT 100)
    UNION ALL
    (SELECT 'esocial','batch',id,created_at,status,environment=2,to_char(period,'YYYY-MM'),
            status='processing' AND protocol IS NOT NULL AND $6
       FROM esocial_batches WHERE $5 ORDER BY created_at DESC LIMIT 100)
    ORDER BY at DESC LIMIT 100
) a
