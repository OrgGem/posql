SELECT o.order_id AS "OrderId", l.line_no AS "LineNo", a.payment_id AS "PaymentId"
FROM orders o JOIN order_lines l USING (order_id)
LEFT JOIN payments a ON a.order_id = o.order_id
ORDER BY o.order_id, l.line_no, a.payment_id NULLS FIRST
LIMIT $2 OFFSET $1
