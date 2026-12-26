SELECT product_id, product_id::bigint AS wide, COALESCE(stock,$1),
       CASE WHEN is_active THEN 1 ELSE 0 END
FROM products WHERE product_id <= $2 ORDER BY product_id
