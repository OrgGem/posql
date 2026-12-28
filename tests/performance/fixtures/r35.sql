SELECT o.order_id AS "OrderId", l.line_no AS "LineNo", l.quantity AS "Quantity"
FROM orders o JOIN order_lines l USING (order_id)
WHERE o.order_id <= $1
ORDER BY l.quantity DESC, o.order_id, l.line_no
LIMIT $2
