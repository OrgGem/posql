SELECT customer_id AS "CustomerId", count(*)::int4 AS "Orders" FROM orders
GROUP BY customer_id HAVING count(*) >= $1
ORDER BY customer_id
LIMIT $3 OFFSET $2
