"""Independent host-only inspection. No program, DEX or library is executed."""
from hashlib import sha1, sha256
from pathlib import Path
from struct import unpack_from as get
from subprocess import check_output
from io import BytesIO
import zipfile
import tempfile
import zlib

ROOT=Path(__file__).resolve().parent


def item(name):
    return bytes.fromhex((ROOT/(name+".hex")).read_text())


def inspect_library(work,blob,abi):
    path=work/"libtrail.so"
    path.write_bytes(blob)
    description=check_output(["/usr/bin/readelf","-Whlsd",path])
    assert b"ELF64" in description and b"DYN (Shared object file)" in description
    assert b"Java_org_example_trail_Home_advance" in description
    assert b"libtrail.so" in description and b"NEEDED" not in description
    assert (b"AArch64" if abi=="arm64-v8a" else b"X86-64") in description


def inspect_apk(work,name):
    raw=item(name)
    with zipfile.ZipFile(BytesIO(raw)) as apk:
        assert apk.testzip() is None
        dex=apk.read("classes.dex")
        assert dex[:8]==b"dex\n035\0" and get("<I",dex,32)==(len(dex),)
        assert sha1(dex[32:]).digest()==dex[12:32] and zlib.adler32(dex[12:])==get("<I",dex,8)[0]
        manifest=apk.read("AndroidManifest.xml")
        assert get("<HHI",manifest,0)==(3,8,len(manifest))
        if name.startswith("trail"):
            for abi in ("x86_64","arm64-v8a"):
                inspect_library(work,apk.read("lib/"+abi+"/libtrail.so"),abi)
    # Walk the actual block a second way, checking v2 signedData against
    # OpenSSL's public-key verifier. Enforce exactly one record per list.
    cd=get("<I",raw,len(raw)-6)[0]
    assert raw[cd-16:cd]==b"APK Sig Block 42"
    size=get("<Q",raw,cd-24)[0]
    pos=cd-size-8
    assert get("<QQI",raw,pos)==(size,size-32,0x7109871a)
    def part(at,end):
        n=get("<I",raw,at)[0]
        assert at+4+n<=end
        return at+4,at+4+n
    signers,finish=part(pos+20,cd-24)
    signer,stop=part(signers,finish)
    assert finish==stop==cd-24
    start,end=part(signer,stop)
    list_start,list_end=part(end,stop)
    entry,last=part(list_start,list_end)
    assert get("<I",raw,entry)==(259,) and last==list_end
    s,e=part(entry+4,last)
    assert e==last
    k,l=part(last,stop)
    assert l==stop and raw[k:l]==item("spki")
    (work/"public").write_bytes(raw[k:l])
    (work/"sig").write_bytes(raw[s:e])
    result=check_output(["/usr/bin/openssl","dgst","-sha256","-keyform","DER",
                         "-verify",work/"public","-signature",work/"sig"],input=raw[start:end])
    assert result.strip()==b"Verified OK"
    print(name,len(raw),sha256(raw).hexdigest(),len(dex),"DEX bytes")


if __name__=="__main__":
    with tempfile.TemporaryDirectory() as path:
        for sample in ("trail","trail2","trail3","pages"):
            inspect_apk(Path(path),sample)
