SELECT DISTINCT previous_order_id AS "PreviousOrderId" FROM orders
ORDER BY previous_order_id NULLS FIRST
LIMIT $2 OFFSET $1
