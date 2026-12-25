"""Independent controls for G8.1 PostgreSQL evidence."""
import unittest

import g81_pg as pg


class Direct(unittest.TestCase):
    def setUp(self):
        self.binary = {"pg_load": "a"*64, "sales_load": "b"*64}
        self.revision = "c"*40
        self.samples = {k: dict(binary=b, bytes=n, sha256=h, bind_types=["int4"]*a)
                        for k, (b, a, n, h) in pg.DIRECT.items()}
        self.report = dict(revision=self.revision, sha256=self.binary, samples=self.samples)

    def test_bind_order_and_exact_byte_hash(self):
        output = b"K1\0count\0J1\0$1::integer\0J2\0$2::integer\n$1::integer\0"
        before = pg.direct_samples("sales_load", output)["J2"]
        after = pg.direct_samples("sales_load", output.replace(b"\n", b" "))["J2"]
        self.assertEqual(before["bind_types"], ["int4", "int4"])
        self.assertEqual(before["bytes"], after["bytes"])
        self.assertNotEqual(before["sha256"], after["sha256"])
        for bad in [output[:-1], output[9:], output.replace(b"J2", b"J1"),
                    output.replace(b"$1", b"$2")]:
            with self.assertRaises(RuntimeError):
                pg.direct_samples("sales_load", bad)

    def test_missing_sql_and_wrong_digest(self):
        self.assertTrue(pg.verify_direct(self.report, self.revision, self.binary))
        for bad in [dict(sha256=self.binary | {"pg_load": "f"*64}),
                    dict(revision="e"*40), dict(samples={})]:
            with self.assertRaises(RuntimeError):
                pg.verify_direct(self.report | bad, self.revision, self.binary)
        self.samples["K1"]["sha256"] = "e"*64
        with self.assertRaises(RuntimeError):
            pg.verify_direct(self.report, self.revision, self.binary)


if __name__ == "__main__":
    unittest.main()
