SELECT DISTINCT o.order_id FROM orders o JOIN shipments USING (order_id)
WHERE delivered_day <= $1 ORDER BY o.order_id
