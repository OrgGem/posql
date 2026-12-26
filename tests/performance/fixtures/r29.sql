SELECT DISTINCT p.product_id FROM products p JOIN order_lines USING (product_id)
WHERE p.product_id <= $1 ORDER BY p.product_id
