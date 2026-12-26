INSERT INTO public.customers(customer_id, customer_name, region_id)
SELECT j, 'Lab ' || j, CASE WHEN j % 2 = 0 THEN 10 ELSE 20 END
FROM generate_series(10,109) AS c(j);
INSERT INTO public.orders
SELECT i, CASE WHEN i <= 500 THEN 1 + (i-1) % 8 ELSE 10 + (i-501) % 100 END,
       NULLIF(i-1,0)
FROM generate_series(1,:orders) AS t(i);
INSERT INTO public.order_lines
SELECT i, k, 1 + (i+k-2) % 6, k, (i % 100 + k)::numeric / 100
FROM generate_series(1,:orders) AS t(i) CROSS JOIN generate_series(1,2) AS s(k);
INSERT INTO public.payments
SELECT j, CASE WHEN i % 5 <> 0 THEN i END,
       CASE WHEN j % 11 <> 0 THEN (j % 101)::numeric / 100 END
FROM (SELECT j, (j+1)/2 AS i FROM generate_series(1,2*:orders) AS p(j)) q;
ANALYZE public.customers, public.regions, public.products,
        public.orders, public.order_lines, public.payments;
