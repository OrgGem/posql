SELECT order_id FROM order_lines GROUP BY order_id
HAVING max(quantity) >= $1 ORDER BY order_id
