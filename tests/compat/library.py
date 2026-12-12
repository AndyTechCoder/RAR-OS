"""Original single-function position-independent DSO for two Android ABIs."""
from struct import pack,pack_into


def shared(cpu,export,delta=0):
    assert 0<=delta<8
    if cpu==62:
        # System V x86-64, JNIEnv*, jclass, lhs, rhs. Return lhs+rhs+delta.
        code=bytes.fromhex("89 d0 01 c8") + (bytes([0x83,0xc0,delta]) if delta else b"") + b"\xc3"
    else:
        assert cpu==183
        # AArch64 W0 = W2 + W3, optional additional immediate, RET X30.
        code=pack("<I",0x0b030040)+(pack("<I",0x11000000|(delta<<10)) if delta else b"")+pack("<I",0xd65f03c0)
    data=bytearray(256)
    def put(value,alignment=8):
        data.extend(bytes(-len(data)%alignment))
        offset=len(data)
        data.extend(value)
        return offset
    names=b"\0libtrail.so\0"+export.encode("ascii")+b"\0"
    strings=put(names)
    text=put(code,16)
    symbols=put(bytes(24)+pack("<IBBHQQ",names.index(export.encode()),0x12,0,1,text,len(code)))
    bucket=put(pack("<5I",1,2,1,0,0))
    tags=[(4,bucket),(5,strings),(6,symbols),(10,len(names)),(11,24),(14,1),(0,0)]
    dynamic=put(b"".join(pack("<QQ",key,val) for key,val in tags))
    size=len(data)
    labels=b"\0.text\0.dynstr\0.dynsym\0.hash\0.dynamic\0.shstrtab\0"
    shstr=put(labels,1)
    sections=put(bytes(64))
    def section(name,kind,flags,offset,n,link,info,alignment,entry):
        put(pack("<IIQQQQIIQQ",labels.index(name.encode()),kind,flags,offset if flags else 0,
                 offset,n,link,info,alignment,entry))
    section(".text",1,6,text,len(code),0,0,16,0)
    section(".dynstr",3,2,strings,len(names),0,0,1,0)
    section(".dynsym",11,2,symbols,48,2,1,8,24)
    section(".hash",5,2,bucket,20,3,0,4,4)
    section(".dynamic",6,2,dynamic,len(tags)*16,2,0,8,16)
    section(".shstrtab",3,0,shstr,len(labels),0,0,1,0)
    data[:7]=b"\x7fELF\x02\x01\x01"
    pack_into("<HHIQQQIHHHHHH",data,16,3,cpu,1,0,64,sections,0,64,56,3,64,7,6)
    def ph(i,kind,flags,offset,n,align):
        pack_into("<IIQQQQQQ",data,64+56*i,kind,flags,offset,offset,offset,n,n,align)
    ph(0,1,5,0,size,16384)
    ph(1,2,4,dynamic,len(tags)*16,8)
    ph(2,0x6474e551,6,0,0,16)
    return bytes(data)
