SELECT o.order_id AS "OrderId", prior.order_id AS "PriorId"
FROM orders o LEFT JOIN orders prior ON prior.order_id = o.previous_order_id
ORDER BY prior.order_id DESC NULLS LAST, o.order_id
LIMIT $2 OFFSET $1
