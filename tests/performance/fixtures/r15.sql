SELECT o.order_id, l.line_no, c.customer_id, p.product_id, p.sku, l.line_total
FROM orders o JOIN customers c USING (customer_id)
JOIN order_lines l USING (order_id) JOIN products p USING (product_id)
WHERE o.order_id <= $1 ORDER BY o.order_id, l.line_no
