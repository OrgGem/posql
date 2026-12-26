SELECT c.customer_id, r.region_id, r.region_code, r.is_active
FROM customers c LEFT JOIN regions r USING (region_id)
WHERE c.customer_id <= $1 ORDER BY c.customer_id
