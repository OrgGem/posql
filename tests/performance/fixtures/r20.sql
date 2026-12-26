SELECT customer_id, COUNT(*)::int FROM orders GROUP BY customer_id HAVING COUNT(*)::int >= $1 ORDER BY customer_id
