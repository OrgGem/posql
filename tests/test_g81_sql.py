import unittest

import g81_sql as sql


REVISION = "a" * 40
BINARY = "b" * 64


def export(revision=REVISION):
    lines = []
    for key, (profile, source, names, query) in sql.expected(revision).items():
        mapping = sql.SALES if source == "CustomersOrders" else sql.CUSTOMERS
        fields = (key, profile, mapping, source, ",".join(names))
        lines.append("\t".join(fields).encode() + b"\t" + query + b"\n")
    return b"".join(lines)


def report(raw):
    return dict(revision=REVISION, sha256=BINARY, samples=sql.parse_samples(raw))


class CompilerProofTests(unittest.TestCase):
    def test_only_large_regression_query_changes_since_g8(self):
        old, new = report(export(sql.G8)), report(export())
        old["revision"] = sql.G8
        sql.verify_compiler(old, sql.G8, BINARY)
        sql.verify_compiler(new, REVISION, BINARY)
        g8, candidate = old["samples"], new["samples"]
        self.assertEqual(len(candidate), 10)
        self.assertEqual([k for k in candidate if candidate[k] != g8[k]], ["large"])
        self.assertEqual(candidate["large"]["bytes"] - g8["large"]["bytes"], len(" LIMIT 1001"))
        # Exact J1/J2 bytes from the saved G8 million-row plans.
        self.assertEqual(candidate["J1"]["sha256"],
                         "1341cf42980064913dc8bc8d3e02275610cdc736f26a79ea851f3d9da642bc5b")
        self.assertEqual(candidate["J2"]["sha256"],
                         "2a6471e7374f8f30f4c1575d2b38dce7b559bbb8958312fdb4e7472a15506bed")
        self.assertEqual(candidate["compat_next"]["mapping"], sql.CUSTOMERS)
        self.assertEqual(candidate["compat_next"]["profile"], sql.SALES)

    def test_rejects_missing_repeated_or_incomplete_samples(self):
        first, remaining = export().split(b"\n", 1)
        for raw in [remaining, first + b"\n" + export(), export()[:-1]]:
            with self.assertRaises(ValueError):
                sql.verify_compiler(report(raw), REVISION, BINARY)

    def test_rejects_one_byte_bind_or_profile_changes(self):
        for before, after in [(b'\n', b' \n'), (b"LIMIT 1001", b"LIMIT 1000"),
                              (b"@take,@last", b"@last,@take"),
                              (b"sales-v2", b"customers-v1")]:
            raw = export().replace(before, after, 1)
            with self.subTest(before=before), self.assertRaises(ValueError):
                sql.verify_compiler(report(raw), REVISION, BINARY)

    def test_rejects_wrong_version_or_binding_types(self):
        original = report(export())
        for change in [dict(revision=sql.G8), dict(sha256="0" * 64)]:
            with self.assertRaises(ValueError):
                sql.verify_compiler(original | change, REVISION, BINARY)
        original["samples"]["J2"]["bind_types"][1] = "int8"
        with self.assertRaises(ValueError):
            sql.verify_compiler(original, REVISION, BINARY)
