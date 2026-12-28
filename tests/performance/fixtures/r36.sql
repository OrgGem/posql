SELECT c.customer_id AS "CustomerId", o.order_id AS "OrderId"
FROM customers c LEFT JOIN orders o USING (customer_id)
WHERE c.customer_id <= $1
ORDER BY o.order_id NULLS FIRST, c.customer_id
LIMIT $3 OFFSET $2
