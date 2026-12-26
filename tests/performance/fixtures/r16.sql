SELECT c.customer_id, o.order_id FROM customers c LEFT JOIN orders o USING (customer_id)
WHERE c.customer_id <= $1 ORDER BY c.customer_id, o.order_id NULLS FIRST
