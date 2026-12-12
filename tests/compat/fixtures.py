"""Offline reference-data generator. Prints canonical lowercase hex only."""
from pathlib import Path
import json
import sys

ROOT = Path(__file__).resolve().parent
sys.path.insert(0,str(ROOT))
import publisher
import packages
import axml
import examples
import programs
import compiler
import waypoints
import respack
import lookout


def generate():
    key = publisher.Fixture()
    yield from publisher.vectors(key)
    yield from packages.vectors(key)
    yield from axml.vectors()
    yield from examples.vectors(key)
    yield from programs.vectors(key)
    yield from compiler.vectors(key)
    yield from waypoints.vectors(key)
    yield from respack.vectors(key)
    yield from lookout.vectors(key)


def main():
    assert sys.argv[1:] in ([],["--emit"])
    known = {}
    for name,data in generate():
        assert name not in known and 0 < len(data) <= 262144
        known[name] = data.hex()
    if sys.argv[1:]:
        print(json.dumps(known,sort_keys=True))
    else:
        for name,data in known.items():
            assert (ROOT/(name+".hex")).read_bytes() == data.encode("ascii")+b"\n", name
        assert set(p.stem for p in ROOT.glob("*.hex")) == set(known) | {"session", "removal", "routes", "postcards", "clients", "sends", "look", "packtrace"}  # connector traces checked by the lab tests
        print(len(known),"public vectors regenerated and compared")


if __name__=="__main__":
    main()
