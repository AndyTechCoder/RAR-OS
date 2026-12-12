"""Original static ELF64 user programs, assembled from the public ABI.
The encoders have no disassembler or loader and never execute their output.
"""
from struct import pack, pack_into
from packages import statement

TEXT = 0x400000
ENTRY = TEXT + 256
RODATA = 0x410000
BSS = 0x420000
W, H = 128, 80

# Syscall numbers on the two target architectures.
NUMBERS = {
    "read": (0,63), "write": (1,64), "openat": (257,56), "close": (3,57),
    "lseek": (8,62), "fsync": (74,82), "fstat": (5,80), "ioctl": (16,29),
    "exit": (60,93), "getpid": (39,172), "getppid": (110,173),
    "clone": (56,220), "wait4": (61,260), "kill": (62,129), "brk": (12,214),
    "getuid": (102,174), "dup": (32,23), "socket": (41,198),
}


class Program:
    def __init__(self, cpu):
        assert cpu in (62,183)
        self.cpu=cpu
        self.arm=cpu==183
        self.code=bytearray()
        self.data=bytearray()
        self.labels={}
        self.links=[]
        self.reg={"ret":0}
        for i in range(4):
            self.reg[chr(97+i)]=(19 if self.arm else 12)+i
        self.params=(0,1,2,3,4,5) if self.arm else (7,6,2,10,8,9)

    def label(self, name):
        assert name not in self.labels
        self.labels[name]=len(self.code)

    def constant(self, value, align=1):
        self.data.extend(bytes(-len(self.data)%align))
        start=len(self.data)
        self.data+=value
        return RODATA+start

    def word(self, n):
        self.code+=pack("<I",n)

    def set(self, dst, value):
        dst=self.reg.get(dst,dst)
        if isinstance(value,str):
            reg=self.reg[value]
            if dst==reg:
                return
            if self.arm:
                self.word(0xaa0003e0|(reg<<16)|dst)
            else:
                self.code+=bytes([0x48|((reg>>3)<<2)|(dst>>3),0x89,0xc0|((reg&7)<<3)|(dst&7)])
            return
        assert -65536<=value<=0xffffffff
        if self.arm:
            if value<0:
                self.word(0x92800000|((~value)<<5)|dst)
            else:
                self.word(0xd2800000|((value&65535)<<5)|dst)
                if value>65535:
                    self.word(0xf2a00000|((value>>16)<<5)|dst)
        else:
            self.code+=bytes([0x48|(dst>>3),0xb8+(dst&7)])+pack("<Q",value&((1<<64)-1))

    def arithmetic(self, op, target, v):
        r=self.reg[target]
        assert -(1<<31)<=v<(1<<31)
        if self.arm:
            assert abs(v)<=4095
            if op=="cmp":
                base=0xf100001f if v>=0 else 0xb100001f
            else:
                assert op=="add"
                base=(0x91000000 if v>=0 else 0xd1000000)|r
            self.word(base|(abs(v)<<10)|(r<<5))
        else:
            self.code+=bytes([0x48|(r>>3),0x81,(0xf8 if op=="cmp" else 0xc0)|(r&7)])+pack("<i",v)

    def memory(self, load, target, pointer, offset=0):
        reg=self.reg[target]
        base=self.reg[pointer]
        assert offset%4==0 and 0<=offset<=124
        if self.arm:
            self.word((0xb9400000 if load else 0xb9000000)|((offset//4)<<10)|(base<<5)|reg)
        else:
            self.code+=bytes([0x40|((reg>>3)<<2)|(base>>3),0x8b if load else 0x89,
                              0x40|((reg&7)<<3)|(base&7)])
            if base&7==4:
                self.code.append(0x24)
            self.code.append(offset)

    def go(self, name, cond="always"):
        if self.arm:
            self.links.append((len(self.code),name,cond))
            self.word(0)
        else:
            if cond=="always":
                self.code.append(0xe9)
            else:
                self.code+=bytes([15,{"eq":0x84,"ne":0x85,"lt":0x8c,"ge":0x8d,
                                      "le":0x8e,"gt":0x8f}[cond]])
            self.links.append((len(self.code),name,cond))
            self.word(0)

    def compare(self, lhs, rhs):
        r=self.reg[lhs]
        s=self.reg[rhs]
        if self.arm:
            self.word(0xeb00001f|(s<<16)|(r<<5))
        else:
            self.code+=bytes([0x48|((s>>3)<<2)|(r>>3),0x39,0xc0|((s&7)<<3)|(r&7)])

    def check(self, value, reg="ret"):
        self.arithmetic("cmp",reg,value)
        self.go("error","ne")

    def call(self, name, *args):
        assert len(args)<=6
        for i,value in enumerate(args):
            self.set(self.params[i],value)
        self.set(8 if self.arm else 0,NUMBERS[name][int(self.arm)])
        if self.arm:
            self.word(0xd4000001)
        else:
            self.code+=b"\x0f\x05"

    def send(self, source, size):
        # A terminal may consume only a prefix. Advance both pointer and
        # remaining length and keep writing until the entire string fits.
        name="more"+str(len(self.code))
        self.set("c",source)
        self.set("d",size)
        self.label(name)
        self.call("write",1,"c","d")
        self.arithmetic("cmp","ret",0)
        self.go("error","le")
        for reg,sub in [("c",False),("d",True)]:
            n=self.reg[reg]
            if self.arm:
                self.word((0xcb000000 if sub else 0x8b000000)|(n<<5)|n)
            else:
                self.code+=bytes([0x49,0x29 if sub else 0x01,0xc0|(n&7)])
        self.arithmetic("cmp","d",0)
        self.go(name,"ne")

    def output(self, text):
        blob=text.encode("ascii")
        self.send(self.constant(blob),len(blob))

    def finish(self):
        self.label("ok")
        self.call("exit",0)
        self.label("error")
        self.call("exit",23)
        return self.elf()

    def elf(self):
        for offset,label,cond in self.links:
            diff=self.labels[label]-offset
            if self.arm:
                assert diff%4==0 and abs(diff)<0x100000
                if cond=="always":
                    w=0x14000000|((diff//4)&0x3ffffff)
                else:
                    w=0x54000000|(((diff//4)&0x7ffff)<<5)|{
                        "eq":0,"ne":1,"lt":11,"ge":10,"gt":12,"le":13}[cond]
                pack_into("<I",self.code,offset,w)
            else:
                pack_into("<i",self.code,offset,diff-4)
        assert len(self.code)+256<65536 and len(self.data)<65536
        blob=bytearray(256)
        blob[:7]=b"\x7fELF\x02\x01\x01"
        blob+=self.code
        text_size=len(blob)
        blob+=bytes(-len(blob)%4096)
        offset=len(blob)
        if not self.data:
            self.data+=bytes(1)
        blob+=self.data
        pack_into("<HHIQQQIHHHHHH",blob,16,2,self.cpu,1,ENTRY,64,0,0,64,56,3,0,0,0)
        def ph(i,flags,start,addr,filesz,memsz):
            pack_into("<IIQQQQQQ",blob,64+56*i,1,flags,start,addr,addr,filesz,memsz,4096)
        ph(0,5,0,TEXT,text_size,text_size)
        ph(1,4,offset,RODATA,len(self.data),len(self.data))
        ph(2,6,0,BSS,0,65536)
        return bytes(blob)


def journal(cpu,version=1):
    p=Program(cpu)
    p.output("Field journal\n" if version==1 else "My field journal\n")
    p.call("openat",-100,p.constant(b"entries.txt\0"),0x442,0o600)
    p.arithmetic("cmp","ret",0)
    p.go("denied","lt")
    p.set("a","ret")
    p.label("history")
    p.call("read","a",BSS,96)
    p.arithmetic("cmp","ret",0)
    p.go("error","lt")
    p.go("prompt","eq")
    p.set("b","ret")
    p.send(BSS,"b")
    p.go("history")
    p.label("prompt")
    p.output("> ")
    p.call("read",0,BSS,96)
    p.arithmetic("cmp","ret",0)
    p.go("close","eq")
    p.go("error","lt")
    p.set("b","ret")
    p.call("write","a",BSS,"b")
    p.compare("ret","b")
    p.go("error","ne")
    p.call("fsync","a")
    p.check(0)
    p.send(BSS,"b")
    p.output("Saved\n" if version==1 else "Entry saved\n")
    p.go("prompt")
    p.label("close")
    p.call("close","a")
    p.check(0)
    p.go("ok")
    p.label("denied")
    p.output("Cannot open journal\n")
    p.go("error")
    return p.finish()


def family(cpu):
    p=Program(cpu)
    p.call("openat",-100,p.constant(b"letters\0"),0x242,0o600)
    p.check(3)
    p.call("write",3,p.constant(b"A"),1)
    p.check(1)
    p.set("a",BSS)
    p.set("c",47)
    p.memory(False,"c","a")
    p.call("getpid")
    p.check(1)
    p.call("clone",17,0,0,0,0)
    p.arithmetic("cmp","ret",0)
    p.go("child","eq")
    p.check(2)
    p.call("wait4",-1,BSS+4,0,0)
    p.check(2)
    p.memory(True,"b","a",4)
    p.check(7<<8,"b")
    p.memory(True,"b","a")
    p.check(47,"b")
    p.call("wait4",-1,BSS+4,0,0)
    p.check(-10)
    p.call("write",3,p.constant(b"C"),1)
    p.check(1)
    p.call("lseek",3,0,0)
    p.check(0)
    p.call("read",3,BSS,4)
    p.check(3)
    p.call("write",1,BSS,3)
    p.check(3)
    p.call("read",3,BSS,1)
    p.check(0)
    p.call("close",3)
    p.check(0)
    p.call("read",3,BSS,1)
    p.check(-9)
    p.go("ok")
    p.label("child")
    p.call("getpid")
    p.check(2)
    p.call("getppid")
    p.check(1)
    p.set("c",48)
    p.memory(False,"c","a")
    p.call("write",3,p.constant(b"B"),1)
    p.check(1)
    p.call("close",3)
    p.check(0)
    p.call("exit",7)
    return p.finish()


def picture(night):
    # Original small pixel-art coastline. Rows are run-length encoded.
    def rgb(s):
        return int(s,16)

    def mix(a,b,scale,n):
        return sum(((((a>>k)&255)*(n-scale)+((b>>k)&255)*scale)//n)<<k for k in (0,8,16))

    sky,glow,ridge,cape,sea,sun,foam=map(rgb,(
        ("0B153F","9C88E7","4C4189","201B4B","263979","DBFFF8","96BEFF") if night else
        ("793B96","FFBD78","BB557D","421D55","854576","FFEEAE","FFAF83")))
    def color(x,y):
        if y<51:
            c=mix(sky,glow,y,51)
            if night and y<31 and (x*x+63*x*y+149*y+37)%601<6:
                c=sun
            if (x-85)**2+(y-33)**2<=13**2:
                if not night or (x-91)**2+(y-28)**2>10**2:
                    c=sun
            if y>=min(31+abs(x-24)//3,38+abs(x-120)//3,42+abs(x-5)//2):
                c=ridge
            if y>=min(32+x//3,42+abs(x-37)//2,36+(128-x)//2):
                c=cape
            if 18<=x<=20 and 25<=y<=40:
                c=cape
            if 17<=x<=21 and 26<=y<=28:
                c=foam if x in (18,19,20) else cape
            if y==25 and 17<=x<=21 or y==24 and 18<=x<=20 or y==23 and x==19:
                c=cape
            return c
        z=y-51
        c=mix(sea,cape,z,42)
        if abs(x-85+((z*7)%5-2))<12-z//4 and z%3!=1:
            c=mix(sun,sea,z,36)
        if z%4==2 and (x+z*11)%49<14:
            c=foam
        if x<22+z//2+(z*7)%6 or x>128-z//3:
            c=cape
        return c
    runs=[]
    for y in range(H):
        for x in range(W):
            pixel=color(x,y)
            if runs and runs[-1][1]==pixel:
                runs[-1][0]+=1
            else:
                runs.append([1,pixel])
    return b"".join(pack("<II",n,c) for n,c in runs)+bytes(8)


def coast(cpu):
    p=Program(cpu)
    p.call("openat",-100,p.constant(b"/dev/fb0\0"),2,0)
    p.check(3)
    p.call("ioctl",3,0x4600,BSS)
    p.check(0)
    p.set("a",BSS)
    for i,n in [(0,W),(4,H),(24,32)]:
        p.memory(True,"b","a",i)
        p.check(n,"b")
    for name,night in [("sunset",False),("moon",True)]:
        p.label(name)
        p.set("a",p.constant(picture(night),8))
        p.set("b",BSS)
        p.label(name+"next")
        p.memory(True,"c","a")
        p.arithmetic("cmp","c",0)
        p.go(name+"present","eq")
        p.memory(True,"d","a",4)
        p.arithmetic("add","a",8)
        p.label(name+"fill")
        p.memory(False,"d","b")
        p.arithmetic("add","b",4)
        p.arithmetic("add","c",-1)
        p.arithmetic("cmp","c",0)
        p.go(name+"fill","ne")
        p.go(name+"next")
        p.label(name+"present")
        p.call("lseek",3,0,0)
        p.check(0)
        p.call("write",3,BSS,W*H*4)
        p.arithmetic("cmp","ret",0)
        p.go("error","le")
        p.call("read",0,BSS,1)
        p.arithmetic("cmp","ret",0)
        p.go("ok","eq")
        p.go("error","lt")
    p.go("sunset")
    return p.finish()


def inspect(cpu):
    p=Program(cpu)
    p.call("getuid")
    p.check(1000)
    p.call("openat",-100,p.constant(b"../elsewhere\0"),0,0)
    p.check(-13)
    p.call("openat",-100,p.constant(b"/etc/config\0"),0,0)
    p.check(-13)
    p.call("socket",2,1,0)
    p.check(-1)
    p.call("kill",317,0)
    p.check(-3)
    p.call("brk",0x72000020)
    p.set("b",0x72000020)
    p.compare("ret","b")
    p.go("error","ne")
    p.call("write",1,0,1)
    p.check(-14)
    p.call("openat",-100,p.constant(b"entry\0"),0x242,0o600)
    p.check(3)
    p.call("dup",3)
    p.check(4)
    p.call("write",3,p.constant(b"hello"),5)
    p.check(5)
    p.call("fstat",3,BSS)
    p.check(0)
    p.set("a",BSS)
    p.memory(True,"b","a",48)
    p.check(5,"b")
    p.call("lseek",4,-3,2)
    p.check(2)
    p.call("read",3,BSS,10)
    p.check(3)
    p.call("write",1,BSS,3)
    p.check(3)
    p.call("read",4,BSS,1)
    p.check(0)
    p.call("close",4)
    p.check(0)
    p.call("close",3)
    p.check(0)
    return p.finish()


def readonly(cpu):
    p=Program(cpu)
    p.call("openat",-100,p.constant(b"empty.txt\0"),0x40,0o400)
    p.check(3)
    p.call("close",3)
    p.check(0)
    p.call("read",0,BSS,1)
    return p.finish()


def limit(cpu,action):
    p=Program(cpu)
    if action=="spin":
        p.label("loop")
        p.go("loop")
    if action=="fault":
        p.set("a",ENTRY)
        p.set("b",0)
        p.memory(False,"b","a")
        p.call("exit",23)
    if action=="stop":
        p.call("clone",17,0,0,0,0)
        p.arithmetic("cmp","ret",0)
        p.go("loop","eq")
        p.check(2)
        p.call("wait4",-1,BSS,1,0)
        p.check(0)
        p.call("kill",2,9)
        p.check(0)
        p.call("wait4",2,BSS,0,0)
        p.check(2)
        p.set("a",BSS)
        p.memory(True,"b","a")
        p.check(9,"b")
        p.go("ok")
        p.label("loop")
        p.go("loop")
        return p.finish()
    return p.elf()


def vectors(key):
    for cpu,suffix in [(62,"x"),(183,"a")]:
        for base,version,rights,data in [
            ("journal",1,3,journal(cpu)), ("journal",2,3,journal(cpu,2)),
            ("family",1,67,family(cpu)), ("coast",1,1,coast(cpu)),
            ("readonly",1,3,readonly(cpu)),
            ("inspect",1,3,inspect(cpu)), ("spin",1,1,limit(cpu,"spin")),
            ("fault",1,1,limit(cpu,"fault")), ("stop",1,65,limit(cpu,"stop")),
        ]:
            name=base+(str(version) if version>1 else "")+suffix
            yield name,data
            yield name+"_sig",statement(key,data,"org.example."+base,version,rights)

    yield "badrights",statement(key,journal(62),"org.example.journal",1,7)
