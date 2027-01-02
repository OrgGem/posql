"""Offline mutations for the collection wire checks. No driver or database required."""
from copy import deepcopy
from itertools import product
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent / "clients/orm"))
import life910
import observe910
from g91 import hashes


def rpc_report():
    clients = {}
    index = 0
    for sid, (group, commands) in enumerate(observe910.fixtures().items(), 1):
        items = clients[group] = []
        tedious = group.endswith("tedious")
        for i, command in enumerate(commands, 1):
            rpc = command["rpc"]
            types = [["Int", "0x26", "4"] if type(v) is int else ["NVarCharN(4000)", "0xe7", "8000"]
                     for _, v in command["wire"]]
            items.append(dict(id=command["id"], index=index, session=sid, request=i+int(tedious),
                              rpc=rpc, nometadata=(not tedious) if rpc else None, types=types, matched=True,
                              roles=command["roles"], slots=len(command["pg"]), columns=command["columns"],
                              rows=len(command["rows"]), compiled=True))
            index += 1
    digests = hashes(observe910.source_files(10)) | dict(gateway="a"*64, client="b"*64)
    return dict(format=10, clients=clients, sha256=digests, sessions_after=0, started=116, rejected=0, rows=432,
                build_feature="posql-server/catalog-lab")


def life_report():
    done = life910.done
    digests = hashes(life910.source_files()) | dict(release="a"*64, lab="b"*64)
    report = dict(format=10, sha256=digests, sessions_after=0)
    for name in ("lab", "release"):
        lab = name == "lab"
        result = report[name] = dict(
            catalog_reload_published_total=1, catalog_reload_rejected_total=2, catalog_epoch=2, reverse_rejected=1,
            flushed=8 if lab else 0, log_errors_total=0, log_dropped_total=0,
            late=done(1000, failed=True), timeout=done(0, failed=True), interrupts={},
            bytes=[done(1000) | dict(rowBytes=1048575), done(1000) | dict(rowBytes=1048576),
                   done(999, failed=True) | dict(rowBytes=1047537)],
            shutdown=done(1000), reload=done(1000) | dict(fresh=done(3) | dict(sortKeys=[None,2,1])))
        for mode, count in product(life910.MODES, life910.COUNTS):
            result[mode+"-"+count] = done(1000, mode=mode, count=count)
        for sid, args in enumerate(life910.life99.cases(), 1):
            phase, action, mode, count = args
            cancel = action == "cancel"
            row = int(phase == "stream")
            response = dict(rows=row, metadata=bool(row), errors=[], done=[], callback="ECANCEL" if cancel else "ECLOSE")
            if cancel:
                response["ack"] = dict(rows=row, done=[["DONE",32,0,0]])
            writer = [[str(sid), "3", str(mode == "rpc").lower(), str(count == "on").lower()]]
            result["interrupts"]["-".join(args)] = dict(session=sid, request=3, response=response,
                                                         cause="attention" if cancel else "disconnect",
                                                         writer=writer if lab and cancel else [])
    return report


class CollectionWireChecks(unittest.TestCase):
    def test_rpc_metadata_roles_and_transport(self):
        valid = rpc_report()
        observe910.verify(valid)
        for mutation in (
            lambda r: r["linq"][0]["columns"][1].__setitem__(2, False),  # empty set
            lambda r: r["dapper"][10]["roles"][-1].__setitem__(2, 21),  # padded bind
            lambda r: r["tedious"][15]["types"][0].__setitem__(2, "4000"),
            lambda r: r["sql-dapper"][3].update(rpc=True),
            lambda r: r["sql-tedious"][6]["roles"][0].__setitem__(1, "list"),
            lambda r: r["sql-dapper"][9]["roles"].reverse(),
        ):
            bad = deepcopy(valid)
            mutation(bad["clients"])
            with self.assertRaises(RuntimeError):
                observe910.verify(bad)

    def test_interrupt_ack_and_catalog_lifecycle(self):
        valid = life_report()
        life910.verify(valid)
        for mutation in (
            lambda r: r["interrupts"]["stream-cancel-rpc-off"]["response"]["ack"].update(done=[]),
            lambda r: r["interrupts"]["lock-cancel-batch-on"]["writer"][0].__setitem__(1, "4"),
            lambda r: r["interrupts"]["stream-disconnect-rpc-off"]["response"].update(ack={}),
            lambda r: r["reload"]["fresh"]["sortKeys"].reverse(),
            lambda r: r.update(reverse_rejected=0),
            lambda r: r["bytes"][1].update(rowBytes=1048575),
            lambda r: r["late"].update(callback="ok"),
        ):
            bad = deepcopy(valid)
            mutation(bad["lab"])
            with self.assertRaises(RuntimeError):
                life910.verify(bad)
