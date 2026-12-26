WITH latest AS (SELECT order_id, max(delivered_day) AS last_day
                FROM shipments GROUP BY order_id)
SELECT order_id, last_day FROM latest WHERE order_id <= $1 ORDER BY order_id
