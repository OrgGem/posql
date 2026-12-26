SELECT o.order_id, count(l.line_no)::int FROM orders o
LEFT JOIN order_lines l USING (order_id) WHERE o.order_id <= $1
GROUP BY o.order_id ORDER BY o.order_id
