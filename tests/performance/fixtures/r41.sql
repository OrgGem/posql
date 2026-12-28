SELECT DISTINCT o.order_id AS "OrderId" FROM orders o JOIN shipments s USING (order_id)
WHERE s.delivered_day <= $1
ORDER BY o.order_id
LIMIT $3 OFFSET $2
