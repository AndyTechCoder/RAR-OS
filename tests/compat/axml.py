"""Build compiled Android XML directly from the test manifest declaration."""
from struct import pack

MISSING = 0xffffffff
ANDROID = "http://schemas.android.com/apk/res/android"
RESOURCES = {
    "label":0x01010001, "name":0x01010003, "exported":0x01010010,
    "minSdkVersion":0x0101020c, "versionCode":0x0101021b,
    "targetSdkVersion":0x01010270, "allowBackup":0x01010280,
}


def chunk(kind, header, data):
    assert (len(data)+len(header))%4==0
    return pack("<HHI",kind,8+len(header),8+len(header)+len(data))+header+data


def length(n):
    assert n<32768
    return bytes([n]) if n<128 else bytes([128+(n>>8),n&255])


def string_pool(values, utf8):
    data=bytearray()
    offsets=[]
    for text in values:
        offsets.append(len(data))
        wide=text.encode("utf-16le")
        units=len(wide)//2
        if utf8:
            raw=text.encode()
            data+=length(units)+length(len(raw))+raw+b"\0"
        else:
            data+=pack("<H",units)+wide+b"\0\0"
    data+=bytes(-len(data)%4)
    meta=pack("<5I",len(values),0,256 if utf8 else 0,28+4*len(values),0)
    return chunk(1,meta,pack("<%dI"%len(offsets),*offsets)+data)


def manifest(package, label, version, activity, permissions=(), utf8=True, minimum=24,
             *, target=33, before=(), after=()):
    values=list(RESOURCES)
    def index(text):
        if text not in values:
            values.append(text)
        return values.index(text)
    ns=pack("<II",index("android"),index(ANDROID))
    nodes=[]
    def add(kind, extension):
        nodes.append(chunk(kind,pack("<II",len(nodes)+1,MISSING),extension))
    def tag(name):
        return pack("<II",MISSING,index(name))
    def start(element,**arguments):
        attrs=bytearray()
        for key,value in sorted(arguments.items(),key=lambda pair:RESOURCES.get(pair[0],0)):
            if type(value) is str:
                raw=encoded=index(value)
                kind=3
            elif type(value) is bool:
                raw,encoded,kind=MISSING,(MISSING if value else 0),18
            else:
                raw,encoded,kind=MISSING,value,16
            domain=MISSING if key=="package" else index(ANDROID)
            attrs+=pack("<IIIHBBI",domain,index(key),raw,8,0,kind,encoded)
        add(0x102,tag(element)+pack("<6H",20,20,len(arguments),0,0,0)+attrs)
    def end(name):
        add(0x103,tag(name))
    add(0x100,ns)
    start("manifest",package=package,versionCode=version)
    start("uses-sdk",minSdkVersion=minimum,targetSdkVersion=target)
    end("uses-sdk")
    for permission in permissions:
        start("uses-permission",name="android.permission."+permission)
        end("uses-permission")
    start("application",label=label,allowBackup=False)
    for name,export,filtered in (*before,(activity,True,True),*after):
        start("activity",name=name,exported=export)
        if filtered:
            start("intent-filter")
            start("action",name="android.intent.action.MAIN")
            end("action")
            start("category",name="android.intent.category.LAUNCHER")
            end("category")
            end("intent-filter")
        end("activity")
    end("application")
    end("manifest")
    add(0x101,ns)
    resources=chunk(0x180,b"",pack("<%dI"%len(RESOURCES),*RESOURCES.values()))
    return chunk(3,b"",string_pool(values,utf8)+resources+b"".join(nodes))


def vectors():
    for utf8 in (True,False):
        yield "manifest8" if utf8 else "manifest16",manifest(
            "example.tide","Café · Tide",3,".Harbor",("POST_NOTIFICATIONS","ACCESS_COARSE_LOCATION"),utf8)
