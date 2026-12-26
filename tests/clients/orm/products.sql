CREATE TABLE public.products (
 product_id int4 PRIMARY KEY,
 sku int8 NOT NULL,
 tier int2 NOT NULL CHECK (tier >= 0 AND tier <= 255),
 stock int2,
 is_active bool,
 price numeric(12,2) NOT NULL CHECK (price > '-Infinity'::numeric AND price < 'Infinity'::numeric),
 published_on date CHECK (published_on >= '0001-01-01'::date AND published_on < '10000-01-01'::date),
 updated_at timestamp(3) NOT NULL CHECK (updated_at >= '0001-01-01'::timestamp AND updated_at < '10000-01-01'::timestamp),
 external_id uuid,
 tag bytea CHECK (pg_catalog.octet_length(tag) <= 16),
 label varchar(80) CHECK (pg_catalog.char_length(label) + pg_catalog.regexp_count(label COLLATE "C", U&'[\+010000-\+10FFFF]') <= 80),
 weight real CHECK (weight > '-Infinity'::real AND weight < 'Infinity'::real),
 ratio float8 NOT NULL CHECK (ratio > '-Infinity'::float8 AND ratio < 'Infinity'::float8)
);
GRANT SELECT ON public.products TO posql_reader;
