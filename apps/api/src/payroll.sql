-- Half-open month boundaries in the operational time zone. Clip the break
-- separately, so a break across midnight is charged to the correct months.
WITH bounds AS (
    SELECT $1::date::timestamp AT TIME ZONE 'America/Sao_Paulo' AS lo,
           ($1::date + interval '1 month') AT TIME ZONE 'America/Sao_Paulo' AS hi
), lines AS (
    SELECT s.id AS shift_id, s.professional_id,
           extract(epoch FROM least(s.ends_at,b.hi)-greatest(s.starts_at,b.lo))::bigint AS planned,
           0::bigint AS gross, 0::bigint AS paused, 0 AS completed, 0 AS pending,
           -- Count gaps once, on the planned line. Include all replacements
           -- and their breaks when checking coverage, irrespective of pay.
           CASE WHEN s.ends_at <= now() THEN (
               SELECT CASE WHEN bool_or(w.exited_at IS NULL) THEN 0 ELSE
                   extract(epoch FROM least(s.ends_at,b.hi)-greatest(s.starts_at,b.lo))::bigint -
                   coalesce(sum(greatest(0, extract(epoch FROM
                       least(s.ends_at,b.hi,w.exited_at)-greatest(s.starts_at,b.lo,w.entered_at)
                   )::bigint)),0)::bigint END
               FROM work_periods w WHERE w.shift_id=s.id AND w.voided_at IS NULL
                 AND w.entered_at<b.hi AND coalesce(w.exited_at,now())>b.lo
           ) ELSE 0 END AS gap,
           s.ends_at <= now() AS ended
    FROM shifts s CROSS JOIN bounds b
    WHERE s.starts_at < b.hi AND s.ends_at > b.lo
    UNION ALL
    SELECT w.shift_id, w.professional_id, 0,
           CASE WHEN w.exited_at IS NULL THEN 0 ELSE
               extract(epoch FROM least(w.exited_at,b.hi)-greatest(w.entered_at,b.lo))::bigint END,
           CASE WHEN w.exited_at IS NULL OR w.resumed_at IS NULL THEN 0 ELSE
               greatest(0,extract(epoch FROM least(w.resumed_at,b.hi)-greatest(w.paused_at,b.lo))::bigint) END,
           (w.exited_at IS NOT NULL)::integer, (w.exited_at IS NULL)::integer, 0, false
    FROM work_periods w CROSS JOIN bounds b
    WHERE w.voided_at IS NULL AND w.entered_at < b.hi AND coalesce(w.exited_at,now()) > b.lo
)
SELECT a.professional_id, p.name AS professional, a.shift_id, l.name AS location,
       to_char(s.starts_at AT TIME ZONE 'America/Sao_Paulo','DD/MM/YYYY HH24:MI') AS starts_at,
       to_char(s.ends_at AT TIME ZONE 'America/Sao_Paulo','DD/MM/YYYY HH24:MI') AS ends_at,
       sum(a.planned)::bigint AS planned, sum(a.paused)::bigint AS paused,
       sum(a.gross-a.paused)::bigint AS worked, sum(a.completed)::bigint AS completed,
       sum(a.pending)::bigint AS pending, max(a.gap) AS gap, bool_or(a.ended) AS ended
FROM lines a JOIN professionals p ON p.id=a.professional_id
JOIN shifts s ON s.id=a.shift_id JOIN locations l ON l.id=s.location_id
GROUP BY a.professional_id, p.name, a.shift_id, l.name, s.starts_at, s.ends_at
ORDER BY lower(p.name), a.professional_id, s.starts_at, a.shift_id;
