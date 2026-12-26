SELECT o.order_id, prev.order_id AS prior_id FROM orders o
LEFT JOIN orders prev ON o.previous_order_id=prev.order_id WHERE o.order_id <= $1 ORDER BY o.order_id
