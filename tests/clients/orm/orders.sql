CREATE TABLE public.orders (
  order_id int4 PRIMARY KEY, customer_id int4 NOT NULL REFERENCES public.customers,
  previous_order_id int4 REFERENCES public.orders
);
CREATE TABLE public.order_lines (
  order_id int4 REFERENCES public.orders, line_no int4,
  product_id int4 NOT NULL REFERENCES public.products, quantity int4 NOT NULL,
  line_total numeric(12,2) NOT NULL CHECK (line_total > '-Infinity'::numeric AND line_total < 'Infinity'::numeric),
  PRIMARY KEY (order_id, line_no)
);
CREATE TABLE public.payments (
  payment_id int4 PRIMARY KEY, order_id int4 REFERENCES public.orders,
  amount numeric(12,2) CHECK (amount > '-Infinity'::numeric AND amount < 'Infinity'::numeric)
);
GRANT SELECT ON public.orders, public.order_lines, public.payments TO posql_reader;
