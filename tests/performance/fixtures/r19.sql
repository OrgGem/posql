SELECT order_id, COALESCE(SUM(quantity)::int,0) AS units,
COALESCE(SUM(line_total),0.0)::numeric(38,2) AS total, MIN(quantity), MAX(quantity)
FROM order_lines WHERE order_id <= $1 GROUP BY order_id ORDER BY order_id
