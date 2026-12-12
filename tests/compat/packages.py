"""Test-only APK and detached ELF writers from public file specifications."""
from hashlib import sha256
import io
from struct import pack, unpack_from
import zipfile
import zlib

ALG=0x0103


def u32(n):
    return pack("<I",n)


def lp(data):
    return u32(len(data))+data


def record(data):
    return lp(lp(u32(ALG)+lp(data)))


def measure(parts):
    digests=[]
    for part in parts:
        for offset in range(0,len(part),1048576):
            chunk=part[offset:offset+1048576]
            digests.append(sha256(b"\xa5"+lp(chunk)).digest())
    return sha256(b"\x5a"+u32(len(digests))+b"".join(digests)).digest()


def signed_zip(key, entries):
    # Original minimal ZIP32 writer. Use stored resources or an independently
    # compressed raw DEFLATE stream. Dates and directory ordering are fixed.
    files, directory=bytearray(), bytearray()
    for path,contents,compress in entries:
        name=path.encode("ascii")
        method=8 if compress else 0
        data=zlib.compress(contents,9,wbits=-15) if compress else contents
        common=pack("<HHHHHIIIH",20,0,method,0,0x5821,zlib.crc32(contents),
                    len(data),len(contents),len(name))
        directory+=b"PK\1\2"+pack("<H",0x0314)+common+pack("<HHHHII",0,0,0,0,0x81a40000,len(files))+name
        files+=b"PK\3\4"+common+b"\0\0"+name+data

    def footer(start):
        return pack("<IHHHHIIH",0x06054b50,0,0,len(entries),len(entries),len(directory),start,0)
    checksum=measure((files,directory,footer(len(files))))
    signed=record(checksum)+lp(lp(key.certificate))+lp(b"")
    signer=lp(signed)+record(key.sign(signed))+lp(key.public)
    pair=u32(0x7109871a)+lp(lp(signer))
    pairs=pack("<Q",len(pair))+pair
    size=pack("<Q",len(pairs)+24)
    block=size+pairs+size+b"APK Sig Block 42"
    package=bytes(files+block+directory+footer(len(files)+len(block)))
    # A different reader checks all entries and their CRCs.
    with zipfile.ZipFile(io.BytesIO(package)) as archive:
        assert archive.namelist()==[name for name,_,_ in entries]
        assert all(archive.read(name)==data for name,data,_ in entries)
    return package


def statement(key,elf,name,version,rights):
    label=name.encode("ascii")
    assert 1<=len(label)<=48
    raw=(b"RARELF00"+elf[18:20]+pack("<HI",rights,version)+sha256(elf).digest()+
         key.identity+label.ljust(48,b"\0"))
    assert len(raw)==128
    return raw+key.sign(b"RAR-LINUX-EXEC-0\0"+raw)


def vectors(key):
    entries=[("first.txt",b"Weather from the point\n",False),
             ("assets/second.txt",b"Harbor tide data \n"*33,True)]
    package=signed_zip(key,entries)
    yield "archive",package
    yield "cross",measure((bytes(1048583),bytes([45])*240,bytes(16)+u32(1048583)+bytes(2)))
    yield "alias",signed_zip(key,[entries[0],("FIRST.txt",b"conflicting",False)])
    yield "escape",signed_zip(key,[("../outside",b"excluded",False)])
    # Negative tests distinguish statement validity from ELF structural validity.
    unsigned=bytearray(64)
    unsigned[18]=62
    yield "detached", statement(key,bytes(unsigned),"test.demo",3,3)
