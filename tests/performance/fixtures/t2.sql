WITH delivered AS (SELECT order_id, delivered_day FROM shipments
                   WHERE delivered_day IS NOT NULL),
     totals AS (SELECT order_id, count(*)::int AS delivered_count
                FROM delivered GROUP BY order_id)
SELECT order_id, delivered_count FROM totals WHERE order_id <= $1 ORDER BY order_id
