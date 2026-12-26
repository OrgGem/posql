TRUNCATE public.shipments,public.payments,public.order_lines,public.orders;
INSERT INTO public.customers(customer_id, customer_name, region_id)
SELECT j, 'Lab ' || j, CASE WHEN j % 2 = 0 THEN 10 ELSE 20 END
FROM generate_series(10,109) AS c(j);
INSERT INTO public.orders
SELECT i, CASE WHEN i <= 500 THEN 1 + (i-1) % 8 ELSE 10 + (i-501) % 100 END,
       NULLIF(i-1,0)
FROM generate_series(1,:orders) AS t(i);
INSERT INTO public.payments
SELECT j, CASE WHEN i % 5 <> 0 THEN i END,
       CASE WHEN j % 11 <> 0 THEN (j % 101)::numeric / 100 END
FROM (SELECT j, (j+1)/2 AS i FROM generate_series(1,2*:orders) AS p(j)) q;
INSERT INTO public.order_lines
SELECT i, k, 1 + (i+k-2) % 6,
       CASE WHEN k = 2 AND i BETWEEN 301 AND 800 THEN 3 ELSE k END,
       (i % 100 + k)::numeric / 100
FROM generate_series(1,:orders) AS t(i) CROSS JOIN generate_series(1,2) AS s(k)
WHERE i NOT BETWEEN 901 AND 1000;

INSERT INTO public.shipments
SELECT 2*i, i, CASE WHEN i % 2 = 1 THEN i END
FROM generate_series(1,:orders) AS t(i) WHERE i % 5 <> 0
UNION ALL
SELECT 2*i+1, i, i+1 FROM generate_series(1,:orders) AS t(i)
WHERE i % 5 <> 0 AND i % 4 = 1;
CREATE INDEX shipments_order_id ON public.shipments(order_id);
ANALYZE public.customers, public.regions, public.products, public.orders,
        public.order_lines, public.payments, public.shipments;
