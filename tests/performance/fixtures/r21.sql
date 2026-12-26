SELECT order_id,AVG(amount)::numeric(38,6) FROM payments WHERE payment_id <= $1 GROUP BY order_id ORDER BY order_id NULLS FIRST
