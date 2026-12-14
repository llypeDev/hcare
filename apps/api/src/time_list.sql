WITH bounds AS (
    SELECT $1::date::timestamp AT TIME ZONE 'America/Sao_Paulo' AS start_at,
           ($1::date+1)::timestamp AT TIME ZONE 'America/Sao_Paulo' AS end_at
)
SELECT s.id, s.version, s.professional_id, p.name AS professional, l.name AS location,
       to_char(s.starts_at AT TIME ZONE 'America/Sao_Paulo','DD/MM/YYYY HH24:MI') AS starts_at,
       to_char(s.ends_at AT TIME ZONE 'America/Sao_Paulo','DD/MM/YYYY HH24:MI') AS ends_at,
       s.ends_at <= now() AS ended, s.starts_at <= now() AS started,
       s.ends_at > now() AND q.id IS NULL AND (s.starts_at AT TIME ZONE 'America/Sao_Paulo')::date
           <= (now() AT TIME ZONE 'America/Sao_Paulo')::date AS can_enter,
       q.id IS NOT NULL AS needs_coverage,
       COALESCE((
         SELECT jsonb_agg(jsonb_build_object(
           'id', w.id, 'professional_id', w.professional_id, 'professional', actual.name,
           'entered_at', to_char(w.entered_at AT TIME ZONE 'America/Sao_Paulo','DD/MM/YYYY HH24:MI:SS'),
           'paused_at', to_char(w.paused_at AT TIME ZONE 'America/Sao_Paulo','DD/MM/YYYY HH24:MI:SS'),
           'resumed_at', to_char(w.resumed_at AT TIME ZONE 'America/Sao_Paulo','DD/MM/YYYY HH24:MI:SS'),
           'exited_at', to_char(w.exited_at AT TIME ZONE 'America/Sao_Paulo','DD/MM/YYYY HH24:MI:SS'),
           'seconds', extract(epoch FROM w.exited_at-w.entered_at-COALESCE(w.resumed_at-w.paused_at, interval '0'))::bigint,
           'recorded_by', coalesce(u.name,'WhatsApp'), 'manual_reason', w.manual_reason,
           'checks', CASE WHEN $3::boolean AND w.voided_at IS NULL THEN coalesce((
                SELECT jsonb_agg(jsonb_build_object(
                    'id',c.id, 'action',c.action, 'radius_m',c.radius_m, 'accuracy_m',c.accuracy_m,
                    'state',coalesce(c.outcome,CASE WHEN c.expires_at<=now() THEN 'skipped'
                           WHEN c.geo_version<>l.geo_version THEN 'changed' ELSE 'pending' END)
                ) ORDER BY c.id) FROM punch_checks c WHERE c.period_id=w.id
           ),'[]'::jsonb) ELSE '[]'::jsonb END,
           'voided_by', v.name, 'void_reason', w.void_reason,
           'voided_at', to_char(w.voided_at AT TIME ZONE 'America/Sao_Paulo','DD/MM/YYYY HH24:MI:SS')
         ) ORDER BY w.entered_at, w.id)
         FROM work_periods w JOIN professionals actual ON actual.id=w.professional_id
         LEFT JOIN users u ON u.id=w.recorded_by LEFT JOIN users v ON v.id=w.voided_by
         WHERE w.shift_id=s.id AND ($2::integer IS NULL OR w.professional_id=$2)
       ),'[]'::jsonb) AS periods
FROM shifts s
CROSS JOIN bounds b
JOIN professionals p ON p.id=s.professional_id
JOIN locations l ON l.id=s.location_id
LEFT JOIN coverage_queue q ON q.id=s.id
WHERE ($2::integer IS NULL OR s.professional_id=$2)
  AND ((s.starts_at < b.end_at AND s.ends_at > b.start_at)
       OR EXISTS (SELECT 1 FROM work_periods w WHERE w.shift_id=s.id
                  AND w.voided_at IS NULL AND w.exited_at IS NULL
                  AND ($2::integer IS NULL OR w.professional_id=$2)))
ORDER BY s.starts_at, s.id;
