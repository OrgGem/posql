SELECT DISTINCT c.customer_id FROM customers c JOIN orders USING (customer_id)
JOIN order_lines USING (order_id) WHERE quantity >= $1 ORDER BY c.customer_id
