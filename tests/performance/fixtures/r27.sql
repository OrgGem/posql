SELECT DISTINCT c.customer_id FROM customers c JOIN orders USING (customer_id)
WHERE c.customer_id <= $1 ORDER BY c.customer_id
