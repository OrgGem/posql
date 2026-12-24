"""CAN-07. Hold an Orders scan after the first joined row and a pending TLS write."""

import g4
import g7_pg
from smoke import admin


def run(cid, pg, service):
    """Use a private variant of L and restore the standard fixture at the end."""
    try:
        # The synchronized policy and index are for cancellation only. The
        # independent SqlClient reader relies on the first three Customers.
        admin(cid, """
            BEGIN;
            UPDATE public.customers SET customer_name = repeat('x', 50) WHERE customer_id > 3;
            INSERT INTO public.customers
                SELECT i, repeat('x', 50), i FROM generate_series(2502, 25000) i;
            TRUNCATE public.orders;
            INSERT INTO public.orders SELECT i, i, true FROM generate_series(1, 25000) i;
            CREATE INDEX orders_page ON public.orders(order_id ASC NULLS FIRST);
            ALTER TABLE public.orders ENABLE ROW LEVEL SECURITY;
            CREATE POLICY pause_orders ON public.orders FOR SELECT TO posql_reader
                USING (CASE WHEN order_id = 850 THEN
                    pg_advisory_xact_lock_shared(7404) IS NOT NULL ELSE true END);
            ANALYZE public.customers;
            ANALYZE public.orders;
            COMMIT;
        """)
        return g4.check_stall(cid, pg, service, pages=True, sales=True)
    finally:
        admin(cid, """
            DROP POLICY IF EXISTS pause_orders ON public.orders;
            ALTER TABLE public.orders DISABLE ROW LEVEL SECURITY;
            DROP INDEX IF EXISTS public.orders_page;
        """)
        g7_pg.fixture(cid, large=True)
