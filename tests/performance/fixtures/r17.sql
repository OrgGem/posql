SELECT o.order_id, l.line_no, p.product_id, r.region_id, a.payment_id, a.amount
FROM orders o JOIN customers c USING (customer_id) JOIN order_lines l USING (order_id)
JOIN products p USING (product_id) LEFT JOIN regions r USING (region_id)
LEFT JOIN payments a ON a.order_id=o.order_id
WHERE o.order_id <= $1 ORDER BY o.order_id, l.line_no, a.payment_id NULLS FIRST
