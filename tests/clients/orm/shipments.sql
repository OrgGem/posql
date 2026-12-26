CREATE TABLE public.shipments (
  shipment_id int4 PRIMARY KEY,
  order_id int4 NOT NULL REFERENCES public.orders(order_id),
  delivered_day int4
);
GRANT SELECT ON public.shipments TO posql_reader;
