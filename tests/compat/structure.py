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


def inspect_library(work,blob,abi,alternate):
    path=work/"libtrail.so"
    path.write_bytes(blob)
    description=check_output(["/usr/bin/readelf","-Whlsd",path])
    assert b"ELF64" in description and b"DYN (Shared object file)" in description
    assert (b"Java_org_example_trail_Home_advance" in description) is not alternate
    assert (b"Java_org_example_trail_Home_altered" in description) is alternate
    assert b"libtrail.so" in description and b"NEEDED" not in description
    assert (b"AArch64" if abi=="arm64-v8a" else b"X86-64") in description


def inspect_apk(work,name):
    raw=item(name)
    with zipfile.ZipFile(BytesIO(raw)) as apk:
        assert apk.testzip() is None
        dex=apk.read("classes.dex")
        assert dex[:8]==b"dex\n035\0" and get("<I",dex,32)==(len(dex),)
        assert sha1(dex[32:]).digest()==dex[12:32] and zlib.adler32(dex[12:])==get("<I",dex,8)[0]
        class_count,classes=get("<II",dex,96)
        assert class_count==(2 if name.startswith(("way","post")) else 1)
        if name=="lookout" or name.startswith("ask"):
            assert all(label+b"\x00" in dex for label in (
                b"Lorg/example/lookout/Home;", b"requestPermissions", b"[Ljava/lang/String;", b"[I"))
            if name != "asknocallback":
                assert all(label+b"\x00" in dex for label in (
                    b"checkSelfPermission", b"onRequestPermissionsResult", b"getAccuracy"))
        if name=="pocket2" or name.startswith("send"):
            assert all(label+b"\x00" in dex for label in (
                b"Lorg/example/card/Home;",b"Landroid/content/Intent;",b"startActivity",
                b"putExtra",b"Share card"))
            if name=="pocket2":
                assert all(label+b"\x00" in dex for label in (
                    b"android.intent.action.SEND",b"android.intent.extra.TEXT",
                    b"setType",b"text/plain",b"createChooser"))
        if name.startswith("post"):
            assert get("<I",dex,classes)[0] < get("<I",dex,classes+32)[0]
            assert all(label+b"\x00" in dex for label in (
                b"Lorg/example/postcard/Detail;",b"Lorg/example/postcard/Home;",
                b"getId",b"findViewById",b"getString",b"setContentView",b"onClick"))
            info=apk.getinfo("resources.arsc")
            assert info.compress_type==zipfile.ZIP_STORED
            assert (info.header_offset+30+len(info.filename))%4==0
            table=apk.read(info)
            assert get("<HHII",table,0)==(2,12,len(table),1)
            for path in ("home","detail"):
                for suffix in ("","-land"):
                    tree=apk.read(f"res/layout{suffix}/{path}.xml")
                    assert get("<HHI",tree,0)==(3,8,len(tree))
        if name.startswith("way"):
            assert get("<I",dex,classes)[0] < get("<I",dex,classes+32)[0]
            assert all(label+b"\x00" in dex for label in (
                b"Lorg/example/waypoints/Detail;",b"Lorg/example/waypoints/Home;",
                b"startActivityForResult",b"setResult",b"onActivityResult"))
        manifest=apk.read("AndroidManifest.xml")
        assert get("<HHI",manifest,0)==(3,8,len(manifest))
        if name.startswith("trail") or name=="dormant":
            for abi in ("x86_64","arm64-v8a"):
                inspect_library(work,apk.read("lib/"+abi+"/libtrail.so"),abi,name=="dormant" and abi=="arm64-v8a")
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
        for sample in ("trail","trail2","trail3","pages","pocket","waypoints","waypoints2","waypoints3","wayinvalid","waysend",
                       "postcard","postcard2","poststring","postxml","postwide","postowner","posttouch","dormant","pocket2",
                       "lookout", *sorted(p.stem for p in ROOT.glob("ask*.hex")),
                       *sorted(p.stem for p in ROOT.glob("send*.hex") if p.stem!="sends")):
            inspect_apk(Path(path),sample)


def inspect_executables(work):
    verified_count = 0
    for label in ("journal","journal2","family","coast","readonly","inspect","spin","fault","stop","sum","sum2","pack","pack2"):
        for suffix,machine in [("x",62),("a",183)]:
            name=label+suffix
            raw=item(name)
            auth=item(name+"_sig")
            assert len(auth)==384 and auth[:8]==b"RARELF00"
            assert auth[16:48]==sha256(raw).digest()
            assert get("<H",auth,8)[0]==get("<H",raw,18)[0]==machine
            assert auth[48:80]==item("pinned")
            path=work/"static.elf"
            path.write_bytes(raw)
            info=check_output(["/usr/bin/readelf","-Whl",path])
            assert b"EXEC (Executable file)" in info and b"INTERP" not in info
            assert info.count(b"LOAD")==3
            if label in ("sum","sum2","pack","pack2"):
                assert b"PHDR" in info and b"GNU_STACK" in info and b"RWE" not in info
                assert auth[10:12] == bytes((3 if label.startswith("pack") else 1,0)) and len(raw) <= 16384
            else:
                assert b"0x400100" in info
            (work/"public").write_bytes(item("spki"))
            (work/"sig").write_bytes(auth[128:])
            verified=check_output(["/usr/bin/openssl","dgst","-sha256","-keyform","DER",
                     "-verify",work/"public","-signature",work/"sig"],input=b"RAR-LINUX-EXEC-0\0"+auth[:128])
            assert verified.strip()==b"Verified OK"
            verified_count += 1
            if label=="coast":
                start=get("<Q",raw,64+56+8)[0]
                cursor=(raw.index(b"\0",start)+8)&~7
                for sample in ("sunset","moon"):
                    surface=bytearray()
                    while True:
                        count=get("<I",raw,cursor)[0]
                        if count==0:
                            cursor+=8
                            break
                        assert len(surface)+4*count<=40960
                        surface+=raw[cursor+4:cursor+8]*count
                        cursor+=8
                    assert len(surface)==40960
                    print(name,sample,sha256(surface).hexdigest())
    assert verified_count == 26
    print(verified_count,"standalone executables verified")


if __name__=="__main__":
    with tempfile.TemporaryDirectory() as path:
        inspect_executables(Path(path))
