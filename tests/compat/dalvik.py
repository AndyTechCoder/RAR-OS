"""Small original assembler for the independently authored DEX 035 samples.
No platform libraries, framework stubs, dex tools or imported bytecode.
"""
from hashlib import sha1
from struct import pack, pack_into
import zlib


def uleb(n):
    assert 0<=n<2**32
    out=[]
    while n>=128:
        out.append((n&127)|128)
        n>>=7
    return bytes(out+[n])


def mutf8(text):
    raw=text.encode("utf-16le")
    result=bytearray(uleb(len(raw)//2))
    for i in range(0,len(raw),2):
        n=int.from_bytes(raw[i:i+2],"little")
        if 0<n<128:
            result.append(n)
        elif n<2048:
            result+=bytes((192|(n>>6),128|(n&63)))
        else:
            result+=bytes((224|(n>>12),128|((n>>6)&63),128|(n&63)))
    return bytes(result)+b"\0"


def shorty(ret,args):
    return "".join("L" if s[0] in "L[" else s for s in (ret,*args))


class Dex:
    def __init__(self, name, parent, interfaces):
        self.name,self.parent,self.interfaces=name,parent,tuple(interfaces)
        self.classes={name:(parent,self.interfaces)}
        self.types={name,parent,*interfaces}
        self.strings=set()
        self.fields=set()
        self.defined_fields=set()
        self.methods=set()
        self.defined_methods={}
        self.protos=set()

    def include(self, other):
        """Merge symbols before assigning any file-local indices."""
        assert self.classes.keys().isdisjoint(other.classes)
        self.classes.update(other.classes)
        self.types.update(other.types)
        self.strings.update(other.strings)
        self.fields.update(other.fields)
        self.defined_fields.update(other.defined_fields)
        self.methods.update(other.methods)
        self.defined_methods.update(other.defined_methods)
        self.protos.update(other.protos)

    def literal_class(self,reg,cls):
        self.types.update([cls,"Ljava/lang/Class;"])
        return [0x1c|(reg<<8),("type",cls)]

    def field(self, name, kind):
        field=(self.name,name,kind)
        self.types.add(kind)
        self.fields.add(field)
        self.strings.add(name)
        self.defined_fields.add(field)
        return field

    def method(self, owner,name,ret="V",args=()):
        proto=(ret,tuple(args))
        self.types.update([ret,owner,*args])
        self.strings.update([shorty(ret,args),name])
        self.protos.add(proto)
        ref=(owner,name,proto)
        self.methods.add(ref)
        return ref

    def define(self,ref,flags,registers=0,instructions=()):
        assert ref[0]==self.name and ref not in self.defined_methods
        self.defined_methods[ref]=(flags,registers,instructions)

    def text(self,reg,s):
        self.strings.add(s)
        return [0x1a|(reg<<8),("string",s)]

    def new(self,reg,cls):
        self.types.add(cls)
        return [0x22|(reg<<8),("type",cls)]

    def encode(self):
        # DEX string order compares UTF-16 code units. The remaining tables
        # use indices into the already ordered tables, not display labels.
        strings=sorted(self.strings|self.types,key=lambda s:s.encode("utf-16be"))
        types=sorted(self.types,key=strings.index)
        protos=sorted(self.protos,key=lambda p:(types.index(p[0]),[types.index(v) for v in p[1]]))
        fields=sorted(self.fields,key=lambda f:(types.index(f[0]),strings.index(f[1]),types.index(f[2])))
        methods=sorted(self.methods,key=lambda m:(types.index(m[0]),strings.index(m[1]),protos.index(m[2])))
        lookup={"type":types,"string":strings,"field":fields,"method":methods}
        image=bytearray(112)
        sections=[(0,1,0)]
        def section(kind,count):
            if count:
                sections.append((kind,count,len(image)))
            return len(image)
        def align():
            image.extend(bytes(-len(image)%4))
        def reserve(kind,size,values):
            off=section(kind,len(values))
            pack_into("<II",image,48+kind*8,len(values),off if values else 0)
            image.extend(bytes(size*len(values)))
            return off

        string_off=reserve(1,4,strings)
        type_off=reserve(2,4,types)
        proto_off=reserve(3,12,protos)
        field_off=reserve(4,8,fields)
        method_off=reserve(5,8,methods)
        classes=sorted(self.classes,key=types.index)
        class_off=reserve(6,32,classes)
        data=len(image)
        params={}
        for args in [p[1] for p in protos]+[self.classes[cls][1] for cls in classes]:
            if args:
                params[args]=0
        section(0x1001,len(params))
        for args in params:
            params[args]=len(image)
            image.extend(pack("<I%dH"%len(args),len(args),*(types.index(s) for s in args)))
            align()
        for i,value in enumerate(types):
            pack_into("<I",image,type_off+4*i,strings.index(value))
        for i,(ret,args) in enumerate(protos):
            pack_into("<III",image,proto_off+12*i,strings.index(shorty(ret,args)),types.index(ret),params.get(args,0))
        for i,(cls,name,kind) in enumerate(fields):
            pack_into("<HHI",image,field_off+8*i,types.index(cls),types.index(kind),strings.index(name))
        for i,(cls,name,proto) in enumerate(methods):
            pack_into("<HHI",image,method_off+8*i,types.index(cls),protos.index(proto),strings.index(name))

        section(0x2002,len(strings))
        for i,value in enumerate(strings):
            pack_into("<I",image,string_off+4*i,len(image))
            image.extend(mutf8(value))
        align()
        code={}
        direct,virtual=[],[]
        section(0x2001,sum(bool(item[2]) for item in self.defined_methods.values()))
        for ref in sorted(self.defined_methods,key=methods.index):
            flags,registers,items=self.defined_methods[ref]
            (direct if flags&(8|2|0x10000) else virtual).append(ref)
            code[ref]=0
            if not items:
                assert flags & 0x100
                continue
            align()
            code[ref]=len(image)
            ins=(0 if flags&8 else 1)+len(ref[2][1])
            assert registers>=ins
            words=[]
            labels={}
            fixes=[]
            outs=0
            for item in items:
                if isinstance(item,int):
                    words.append(item&65535)
                elif item[0]=="label":
                    assert item[1] not in labels
                    labels[item[1]]=len(words)
                elif item[0]=="jump":
                    fixes.append((len(words),item[1]))
                    words.append(0)
                else:
                    if item[0]=="method":
                        outs=max(outs,words[-1]>>12)
                    words.append(lookup[item[0]].index(item[1]))
            for fix,label in fixes:
                distance=labels[label]-(fix-1)
                assert -32768<=distance<32768 and distance
                words[fix]=distance&65535
            image.extend(pack("<HHHHII",registers,ins,outs,0,0,len(words)))
            image.extend(pack("<%dH"%len(words),*words))

        section(0x2000,len(classes))
        for i,owner in enumerate(classes):
            parent,interfaces=self.classes[owner]
            pack_into("<8I",image,class_off+32*i,types.index(owner),1,types.index(parent),
                      params.get(interfaces,0),0xffffffff,0,len(image),0)
            members=sorted((f for f in self.defined_fields if f[0]==owner),key=fields.index)
            groups=[[ref for ref in group if ref[0]==owner] for group in (direct,virtual)]
            image.extend(uleb(0)+uleb(len(members))+uleb(len(groups[0]))+uleb(len(groups[1])))
            prior=0
            for f in members:
                index=fields.index(f)
                image.extend(uleb(index-prior)+uleb(2))
                prior=index
            for group in groups:
                prior=0
                for ref in group:
                    index=methods.index(ref)
                    flags=self.defined_methods[ref][0]
                    image.extend(uleb(index-prior)+uleb(flags)+uleb(code[ref]))
                    prior=index
        align()
        map_off=section(0x1000,1)
        image.extend(pack("<I",len(sections)))
        for kind,count,off in sections:
            image.extend(pack("<HHII",kind,0,count,off))
        image[:8]=b"dex\n035\0"
        pack_into("<IIIIII",image,32,len(image),112,0x12345678,0,0,map_off)
        pack_into("<II",image,104,len(image)-data,data)
        image[12:32]=sha1(image[32:]).digest()
        pack_into("<I",image,8,zlib.adler32(image[12:]))
        return bytes(image)


def invoke(style,ref,*regs):
    opcode={"virtual":0x6e,"super":0x6f,"direct":0x70,"static":0x71,"interface":0x72}[style]
    assert len(regs)<=5 and all(0<=r<16 for r in regs)
    head=opcode|(len(regs)<<12)|((regs[4]<<8) if len(regs)>4 else 0)
    return [head,("method",ref),sum(r<<(4*i) for i,r in enumerate(regs[:4]))]


def constant(reg,n):
    assert 0<=reg<256 and -32768<=n<32768
    return [0x13|(reg<<8),n&65535]


def result(reg,reference=False):
    return [(0x0c if reference else 0x0a)|(reg<<8)]


def field(op,reg,owner,value):
    code={"iget":0x52,"iget-object":0x54,"iput":0x59,"iput-object":0x5b}[op]
    return [code|(reg<<8)|(owner<<12),("field",value)]
