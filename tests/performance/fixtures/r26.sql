SELECT previous_order_id FROM orders WHERE order_id <= $1 INTERSECT SELECT order_id FROM payments WHERE payment_id <= $1
