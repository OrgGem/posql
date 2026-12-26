#!/usr/bin/env python3
"""R17 single-session diagnosis on L. No production traffic. Never score profile runs."""
import argparse
import json
from pathlib import Path
import sys
import tempfile

sys.path.insert(0,str(Path.cwd()/"tests/clients/orm"))
from diagnose94 import (events, explain, fx, g91, g92, g4, g7_lab, lab, hashes,
                        require, postgres, docker, save)


def session(cid, binary, settings, login, cert, tds, cases, count, *, legacy):
    with g4.gateway(cert, settings, tds, login, binary=binary) as service:
        service.get("/ready")
        offset=service.log.stat().st_size
        reads=g92.execute(cid,service.client,["dotnet",g91.CLIENT,"g94","dapper",cases])
        require(len(reads)==count and all(r["metadata"] and r["verifiedRows"]==900 for r in reads),
                "incomplete R17")
        def snapshot():
            return service.log.read_bytes()[offset:].decode()
        g4.eventually(lambda:len(events(snapshot(),"tds"))>=count,"missing diagnostics")
        logs=snapshot()
        # S1 predates setup_us and the separate compiler phase breakdown.
        setups=events(logs,"setup")
        require(len(setups)==(0 if legacy else 1),"unexpected setup events")
        setup=None if legacy else setups[0]
        tds=events(logs,"tds")
        pg=events(logs,"pg")
        compiler=events(logs,"compiler")
        wire=events(logs,"compile")
        require(count==len(pg)==len(tds)==len(wire),"missing profile event")
        require(len(compiler)==(0 if legacy else count),"incomplete compiler events")
        session_id=tds[0]["session"]
        if setup is not None:
            require(setup["session"]==session_id,"wrong session")
        require([p["select_hit"] for p in pg]==[0]+[1]*(count-1),"wrong cache sequence")
        require(service.metric("queries_failed_total")==0 and service.metric("rows_total")==900*count,
                "failed reads or inconsistent rows")
        for t,p,c in zip(tds,pg,wire,strict=True):
            require(t["session"]==session_id==c["session"] and t["request"]==c["request"],
                    "ambiguous correlation")
            require(t["rows"]==p["rows"]==900,"wrong row count")
        return dict(setup=setup,tds=tds,pg=pg,compiler=compiler,compile=wire,sessions_after=0)


def main(args):
    require(not args.out.exists(),"choose a fresh report file")
    meta=json.loads((args.source/"manifest.json").read_text())
    files=json.loads(args.files.read_text())
    binaries={"A":Path(files["S1"]["path"]), "B":Path(files["B"]["path"])}
    signature=hashes(binaries)
    require(signature==dict(A=meta["inputs"]["hashes"]["S1"], B=meta["inputs"]["hashes"]["B"]),
            "wrong diagnostic binaries")
    item=next(s for s in meta["plan"] if s["code"]=="R17")
    require(item["orders"]==1_000_000 and item["n"]==250,"requires the L profile")
    with tempfile.TemporaryDirectory() as tmp, postgres(parallel_lab=True) as (cid,pg):
        folder=Path(tmp)
        pg,cert,tds,login=g7_lab.secure_pg(cid,pg,folder)
        fx.install(cid,orders=item["orders"])
        require(lab.fingerprint(cid,item["orders"])==json.loads((args.source/"fixture.json").read_text()),
                "changed fixture")
        docker("exec","-i","-u","postgres",cid,"sh","-ec",
               'umask 077; cat > "$PGDATA/reader94.pem"',sql=Path(pg["POSQL_PG_CA"]).read_text())
        oracle=json.loads(lab.expected(cid,folder,item).read_text())
        source=fx.inventory()
        cases=folder/"cases.json"
        count=20
        save(cases,dict(queries=source["queries"],cases=[oracle]*count))
        settings=pg|dict(POSQL_SQL_PROFILE="catalog-v1",POSQL_CATALOG_FILE=str(fx.CATALOG),POSQL_PROFILE="1")
        data=dict(orders=item["orders"],partial=True,profile=True,sessions=1,client="dapper",
                  binary=signature,native=explain(cid,pg,"R17",oracle),gateway={})
        for name,binary in binaries.items():
            data["gateway"][name]=session(cid,binary,settings,login,cert,tds,cases,count,legacy=name=="A")
            g4.connections(cid,0)
        save(args.out,data)
    print("PASS R17 on L, single-session diagnostics only, 40 reads")


if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    for arg in ("files","source","out"):
        parser.add_argument("--"+arg,required=True,type=Path)
    main(parser.parse_args())
