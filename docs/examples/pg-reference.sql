-- Chỉ chạy bằng psql trong PostgreSQL 17 tạm, database trống.
-- Tất cả thay đổi nằm trong một giao dịch và được rollback.
\set ON_ERROR_STOP on
BEGIN;
SHOW server_version;
CREATE ROLE posql_demo_reader NOLOGIN;
CREATE TABLE public.customers (
    customer_id integer PRIMARY KEY,
    customer_name varchar(50),
    sort_key integer
);
INSERT INTO public.customers VALUES
    (1, NULL, NULL), (2, 'Huế', 2), (3, 'Đà Nẵng', 1);
GRANT USAGE ON SCHEMA public TO posql_demo_reader;
GRANT SELECT ON public.customers TO posql_demo_reader;
SET LOCAL ROLE posql_demo_reader;

-- SEL-01, SEL-02, RPC-01, RPC-02
SELECT 1 AS "Value";
PREPARE customer_list(integer) AS
    SELECT customer_id AS "Id", customer_name AS "Name"
    FROM public.customers
    WHERE customer_id > $1
    ORDER BY customer_id ASC NULLS FIRST
    LIMIT 2;
EXECUTE customer_list(0);
EXECUTE customer_list(1);
EXECUTE customer_list(NULL);
PREPARE repeat_parameter(integer) AS SELECT $1 + $1 AS "Total";
EXECUTE repeat_parameter(7);

-- ORD-01, TYPE-01, TYPE-02
SELECT customer_id AS "Id" FROM public.customers
    ORDER BY sort_key ASC NULLS FIRST, customer_id ASC NULLS FIRST LIMIT 1;
SELECT count(*) AS n, pg_typeof(count(*)) AS native_type FROM public.customers;
SELECT COALESCE(CAST(NULL AS varchar(3)), 'abcdef') AS naive,
       CAST(COALESCE(CAST(NULL AS varchar(3)), 'abcdef') AS varchar(3)) AS bounded;
SELECT has_table_privilege(current_user, 'public.customers', 'UPDATE') AS can_update;

-- SEL-03. Chỉ vai trò tạo dữ liệu mẫu được dùng để thay đổi bản ghi.
RESET ROLE;
UPDATE public.customers SET customer_name = 'Hà Nội' WHERE customer_id = 2;
SET LOCAL ROLE posql_demo_reader;
EXECUTE customer_list(0);
DEALLOCATE customer_list;
DEALLOCATE repeat_parameter;
RESET ROLE;
ROLLBACK;
