SELECT o.order_id FROM orders o LEFT JOIN order_lines l USING (order_id)
WHERE o.order_id <= $1 AND l.line_no IS NULL ORDER BY o.order_id
