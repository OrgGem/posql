SELECT o.order_id, max(delivered_day) FROM orders o
LEFT JOIN shipments USING (order_id) WHERE o.order_id <= $1
GROUP BY o.order_id ORDER BY o.order_id
