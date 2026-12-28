SELECT o.order_id AS "OrderId", l.line_no AS "LineNo", l.quantity AS "Quantity"
FROM orders o JOIN order_lines l USING (order_id)
WHERE (o.order_id, l.line_no) > ($1, $2)
ORDER BY o.order_id, l.line_no
LIMIT $3
