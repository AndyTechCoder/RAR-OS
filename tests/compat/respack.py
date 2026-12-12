"""Original classic resource tables and binary layouts for Postcard.
No platform tool, SDK binary, generated resource library or XML input."""
from struct import pack
import axml
from axml import MISSING, ANDROID, chunk, string_pool
from dalvik import Dex,constant,field,invoke,result
from examples import ACT,BUNDLE,VIEW,COLUMN,TEXT,BUTTON,CLICK,CONTEXT,STRING,CHARS,OBJECT,PREF,EDITOR,METER
from packages import signed_zip
from waypoints import INTENT, CLASS, EDIT, EDITABLE, RESULT, number

APP="org.example.postcard"
HOME="Lorg/example/postcard/Home;"
DETAIL="Lorg/example/postcard/Detail;"

# The three index spaces deliberately have unrelated orders.
NAMES={
    "string":["hint","title","change","save","preview","accept","ack","denied","cancel","done","other"],
    "layout":["detail","home"],
    "id":["action","status","root","message","heading","save_draft","meter","absent"],
}
TEXTS={
    "title":"A note from home","hint":"Your message","change":"Preview","save":"Save draft",
    "preview":"Your postcard","accept":"Use changes","ack":"Draft saved","denied":"Storage is off",
    "cancel":"Back to cancel","done":"Changes kept","other":"A day at sea",
}
WIDE={"title":"Postcard studio","hint":"Write your message here","preview":"Preview postcard",
      "ack":"Saved on this device"}
ATTR={"orientation":0x010100c4,"id":0x010100d0,"layout_width":0x010100f4,
      "layout_height":0x010100f5,"text":0x0101014f,"hint":0x01010150}


def rid(kind,key):
    return 0x7f000000 | ((list(NAMES).index(kind)+1)<<16) | NAMES[kind].index(key)


def path(key,land):
    return "res/layout"+("-land" if land else "")+"/"+key+".xml"


def table(case):
    utf8=case!="postwide"
    types=string_pool(list(NAMES),False)
    names=[name for bucket in NAMES.values() for name in bucket]
    keys=string_pool(sorted(names,reverse=True),True)
    def key(name):
        return sorted(names,reverse=True).index(name)
    # A leading unused literal makes it impossible for table string
    # indices and XML attribute indices to coincide by construction.
    literals=["Unselected"]
    def literal(s):
        if s not in literals: literals.append(s)
        return literals.index(s)
    def block(kind,land,mask):
        entries=bytearray()
        offsets=[]
        for i,name in enumerate(NAMES[kind]):
            if (land and not mask[i]) or (not land and case=="resdefault" and name=="title"):
                offsets.append(MISSING)
                continue
            offsets.append(len(entries))
            if kind=="string":
                text=(WIDE if land else TEXTS)[name]
                if case=="poststring" and name=="title" and not land: text="A note from Rome"
                ty,value=3,literal(text)
            elif kind=="layout":
                xml=path(name,land)
                if case=="respath" and land and name=="home": xml=path("detail",False)
                ty,value=3,literal(xml)
            else:
                ty,value=18,0
            if case=="resvalue" and name=="title" and land: ty=1
            if case=="resindex" and name=="hint" and not land: value=0x80000000
            if case=="resbool" and name=="root": value=MISSING
            label=key("change" if case=="reskey" and land and name=="title" else name)
            entries+=pack("<HHIHBBI",8,0,label,8,0,ty,value)
        if case=="resoverlap" and kind=="id": offsets[-1]=offsets[0]
        if case=="resoffset" and kind=="layout": offsets[0]=0xfffffffc
        config=bytearray(pack("<I",64)+bytes(60))
        if land: config[12]=2
        if case=="resqual" and land: config[30:32]=pack("<H",600)
        if case=="resconfig" and land: config[12]=0
        n=len(offsets)
        header=pack("<B3xII",list(NAMES).index(kind)+1,n,84+4*n)+config
        return chunk(0x201,header,pack("<%dI"%n,*offsets)+entries)
    blocks=bytearray()
    # Layout is physically first but has type ID 2.
    for kind in ("layout","id","string"):
        varied=[kind=="layout" or (kind=="string" and k in WIDE) for k in NAMES[kind]]
        n=len(varied)
        count=0x40000000 if kind=="id" and case=="rescount" else n
        masks=[0x80 if v else 0 for v in varied]
        if kind=="string" and case=="resmask": masks[0]=0
        blocks+=chunk(0x202,pack("<B3xI",list(NAMES).index(kind)+1,count),pack("<%dI"%n,*masks))
        blocks+=block(kind,False,varied)
        if any(varied): blocks+=block(kind,True,varied)
    name="org.example.foreign" if case=="respackage" else APP
    meta=pack("<I",0x7f)+name.encode("utf-16le").ljust(256,b"\0")
    meta+=pack("<5I",288,0,288+len(types) if case!="respools" else 288,0,0)
    package=chunk(0x200,meta,types+keys+blocks)
    values=string_pool(literals,utf8)
    if case=="resterm":
        p=values.index(b"Unselected\0")+len("Unselected")
        values=values[:p]+b"!"+values[p+1:]
    return chunk(2,pack("<I",1),values+package)


def layout(key,land,version,case):
    detail=key=="detail"
    # Exercise rejection in the dormant landscape-only secondary tree.
    bad=case if detail and land else ""
    pool=list(ATTR)
    def idx(name):
        if name not in pool: pool.append(name)
        return pool.index(name)
    ns=idx(ANDROID if bad!="resnamespace" else "urn:substituted")
    namespace=pack("<II",idx("a"),ns)
    nodes=[]
    def add(kind,extra):
        nodes.append(chunk(kind,pack("<II",len(nodes)+1,MISSING),extra))
    def tag(name):
        return pack("<II",MISSING,idx(name))
    def start(name,ident,content=None,hint=False):
        ident="heading" if ident=="message" and bad=="resduplicate" else ident
        if ident=="action" and bad=="resvariant": ident="absent"
        identifier=rid("id",ident)
        if ident=="action":
            if bad=="resforeign": identifier^=0x7e000000
            if bad=="reswrong": identifier=rid("string","title")
            if bad=="resabsent": identifier|=0xffff
        attrs={
            "id":(1,identifier,"@+id/"+ident),
            "layout_width":(16,MISSING,"match_parent"),
            "layout_height":(17,MISSING-1,"wrap_content"),
        }
        if case=="postwide" and ident=="action":
            attrs["layout_width"]=(16,MISSING-1,"wrap_content")
        if case=="postwide" and ident=="root":
            attrs["layout_height"]=(16,MISSING,"match_parent")
        if name=="LinearLayout": attrs["orientation"]=(16,1,"vertical")
        if content:
            attr="hint" if hint else "text"
            if content.startswith("="):
                value=content[1:]
                attrs[attr]=(3,idx(value),value)
            else:
                raw=None if ident=="heading" else "@string/"+content
                if bad=="resraw" and ident=="action": raw="@string/other"
                attrs[attr]=(1,rid("string",content),raw)
        encoded=bytearray()
        order=sorted(attrs,key=ATTR.get)
        if bad=="resattr" and name=="EditText": order.append("id")
        for attr in order:
            ty,value,raw=attrs[attr]
            domain=MISSING if bad=="resnsattr" and attr=="hint" else ns
            if bad=="resconstant" and attr=="layout_width": ty=3
            encoded+=pack("<IIIHBBI",domain,idx(attr),MISSING if raw is None else idx(raw),8,0,ty,value)
        pos=order.index("id")+1
        if bad=="resposition": pos+=1
        add(0x102,tag(name)+pack("<6H",20,20,len(order),pos,0,0)+encoded)
    def end(name):
        add(0x103,tag(name))
    def leaf(name,*args):
        start(name,*args)
        end(name)
    add(0x100,namespace)
    start("LinearLayout","root")
    title="preview" if detail else "title"
    if case=="postxml" and not land and not detail: title="other"
    leaf("TextView","heading",title)
    leaf("EditText","message","hint",True)
    if version==2 and detail: leaf("ProgressBar","meter")
    leaf("Button","action","accept" if detail else "change")
    if not detail: leaf("Button","save_draft","save")
    leaf("TextView","status","cancel" if detail else ("=Only on this device" if land else "=Private · café"))
    end("LinearLayout")
    add(0x101,namespace)
    mapping=list(ATTR.values())
    if bad=="resmap": mapping[-2],mapping[-1]=mapping[-1],mapping[-2]
    return chunk(3,b"",string_pool(pool,land)+chunk(0x180,b"",pack("<6I",*mapping))+b"".join(nodes))

def component(detail,version,case):
    cls=DETAIL if detail else HOME
    d=Dex(cls,ACT,[CLICK])
    box=d.field("message",EDIT)
    if not detail:
        status=d.field("status",TEXT)

    def call(owner,name,kinds,regs,ret="V",reg=None,mode="virtual"):
        if case in ("postowner","postdesc","postdispatch") and owner in (ACT,CONTEXT):
            if name in ("findViewById","setContentView","getString"):
                owner=cls
                if name=="findViewById":
                    if case=="postdesc": ret=BUTTON
                    if case=="postdispatch": mode="direct"
        code=invoke(mode,d.method(owner,name,ret,kinds),*regs)
        if reg is not None: code+=result(reg,ret.startswith("L"))
        return code

    def cast(ty,reg=1):
        d.types.add(ty)
        return [0x1f|(reg<<8),("type",ty)]

    def find(name,ty,reg=1):
        return number(2,rid("id",name))+call(ACT,"findViewById",["I"],[7,2],VIEW,reg)+cast(ty,reg)

    def set(listener=7):
        return call(VIEW,"setOnClickListener",[CLICK],[1,listener])

    def prefs():
        return constant(4,0)+call(ACT,"getPreferences",["I"],[7,4],PREF,3)

    def set_text():
        return call(TEXT,"setText",[CHARS],[1,2])

    def show(label):
        return (field("iget-object",1,7,status)+number(2,rid("string",label))+
                call(TEXT,"setText",["I"],[1,2]))

    def failed():
        # A failed application invariant must terminate, never acknowledge.
        return [("label","bad")]+constant(2,0)+call(ACT,"setContentView",["I"],[7,2])+[0x0e]

    d.define(d.method(cls,"<init>"),0x10001,1,invoke("direct",d.method(ACT,"<init>"),0)+[0x0e])
    for method in ("onStart","onResume","onPause","onStop","onRestart","onDestroy"):
        d.define(d.method(cls,method),4,1,call(ACT,method,[],[0],mode="super")+[0x0e])
    create=call(ACT,"onCreate",[BUNDLE],[7,8],mode="super")
    resource=rid("layout","detail" if detail else "home")
    if case=="posttype": resource=rid("id","root")
    create+=number(2,resource)+call(ACT,"setContentView",["I"],[7,2])
    create+=find("root",COLUMN)
    create+=call(VIEW,"getId",[],[1],"I",0)+number(2,rid("id","root"))+[0x2033,("jump","bad")]
    create+=find("absent",BUTTON)+[0x0139,("jump","bad")]
    if case=="postnull": create+=call(VIEW,"getId",[],[1],"I",0)
    if case=="postcast": create+=find("heading",EDIT)
    if case=="postinteger": create+=constant(1,42)+cast(TEXT)
    if case=="postprimitive": create+=find("heading","I")
    if case=="postindex": create+=[0x011f,65535]
    if case=="postuninit": create+=d.new(1,EDIT)+cast(TEXT)
    if case=="postjoin":
        create+=find("heading",TEXT)+constant(0,1)+[0x0038,("jump","joined")]
        create+=cast(EDIT)+[("label","joined")]
        create+=call(EDIT,"getText",[],[1],EDITABLE,2)
    if case=="postsplit": create+=constant(0,1)+[0x0038,3]+cast(VIEW)
    create+=find("message",EDIT)+find("message",VIEW,0)+[0x1033,("jump","bad")]
    create+=field("iput-object",1,7,box)
    if case=="posttouch" and not detail: create+=set()
    if detail:
        create+=call(ACT,"getIntent",[],[7],INTENT,4)+d.text(3,"message")
        create+=call(INTENT,"getStringExtra",[STRING],[4,3],STRING,2)
    else:
        create+=prefs()+d.text(4,"body")+d.text(5,"")
        create+=call(PREF,"getString",[STRING,STRING],[3,4,5],STRING,2,"interface")
    create+=set_text()
    create+=find("action",BUTTON)+set()
    # Explicit replacement, including a temporary clear.
    create+=constant(0,0)+set(0)
    if case!="postclear": create+=set()
    if detail:
        if version==2:
            create+=find("meter",METER)+constant(2,65)+call(METER,"setProgress",["I"],[1,2])
    else:
        create+=find("save_draft",BUTTON)+set()
        create+=find("status",TEXT)+field("iput-object",1,7,status)
        if case=="postbadtext":
            create+=number(2,rid("id","heading"))+call(TEXT,"setText",["I"],[1,2])
        if case=="postmissing":
            create+=constant(2,0)+call(CONTEXT,"getString",["I"],[7,2],STRING,2)
        if case=="postsecond":
            create+=number(2,resource)+call(ACT,"setContentView",["I"],[7,2])
    create+=[0x0e]+failed()
    d.define(d.method(cls,"onCreate","V",[BUNDLE]),4,9,create)

    click=field("iget-object",1,7,box)
    click+=call(EDIT,"getText",[],[1],EDITABLE,2)+call(OBJECT,"toString",[],[2],STRING,2)
    click+=call(VIEW,"getId",[],[8],"I",0)
    if case=="posttouch" and not detail:
        click+=number(1,rid("id","message"))+[0x1033,("jump","next")]
        click+=show("other")+[0x0e,("label","next")]
    click+=number(1,rid("id","action"))
    if detail:
        click+=[0x1033,("jump","bad")]
        click+=d.new(0,INTENT)+call(INTENT,"<init>",[],[0],mode="direct")+d.text(3,"reply")
        click+=call(INTENT,"putExtra",[STRING,STRING],[0,3,2],INTENT,0)
        click+=constant(5,-1)+call(ACT,"setResult",["I",INTENT],[7,5,0])+call(ACT,"finish",[],[7])+[0x0e]
    else:
        click+=[0x1033,("jump","save")]
        click+=d.new(0,INTENT)+d.literal_class(1,DETAIL)
        click+=call(INTENT,"<init>",[CONTEXT,CLASS],[0,7,1],mode="direct")+d.text(3,"message")
        click+=call(INTENT,"putExtra",[STRING,STRING],[0,3,2],INTENT,0)
        click+=constant(4,37)+call(ACT,"startActivityForResult",[INTENT,"I"],[7,0,4])+[0x0e]
        click+=[("label","save")]+number(1,rid("id","save_draft"))+[0x1033,("jump","bad")]
        click+=prefs()+call(PREF,"edit",[],[3],EDITOR,3,"interface")+d.text(4,"body")
        click+=call(EDITOR,"putString",[STRING,STRING],[3,4,2],EDITOR,3,"interface")
        click+=call(EDITOR,"commit",[],[3],"Z",3,"interface")+[0x0338,("jump","off")]
        click+=show("ack")+[0x0e,("label","off")]+show("denied")+[0x0e]
        receive=call(ACT,"onActivityResult",RESULT,[7,8,9,10],mode="super")
        receive+=constant(0,37)+[0x0833,("jump","bad"),0x0938,("jump","cancel")]
        receive+=constant(0,-1)+[0x0933,("jump","bad"),0x0a38,("jump","bad")]
        receive+=d.text(3,"reply")+call(INTENT,"getStringExtra",[STRING],[10,3],STRING,2)
        receive+=[0x0238,("jump","bad")]+field("iget-object",1,7,box)+set_text()
        receive+=field("iget-object",1,7,status)+number(2,rid("string","done"))
        receive+=call(CONTEXT,"getString",["I"],[7,2],STRING,2)+set_text()+[0x0e]
        receive+=[("label","cancel"),0x0a39,("jump","bad")]+field("iget-object",1,7,status)
        receive+=d.text(2,"Draft unchanged")+set_text()+[0x0e]+failed()
        d.define(d.method(cls,"onActivityResult","V",RESULT),4,11,receive)
    d.define(d.method(cls,"onClick","V",[VIEW]),1,9,click+failed())
    return d


def application(signer,case,version=1):
    program=component(False,version,case)
    program.include(component(True,version,case))
    manifest=axml.manifest(APP,"Postcard",version,".Home",minimum=26,target=28,
                           after=[(".Detail",False,False)])
    entries=[("resources.arsc",table(case),case=="rescompressed"),("AndroidManifest.xml",manifest,True),
             ("classes.dex",program.encode(),True)]
    for name in ("home","detail"):
        for land in (False,True):
            entries.append((path(name,land),layout(name,land,version,case),True))
    if case=="resalign": entries.insert(0,("assets/x",b"a",False))
    if case=="resmissing": entries.pop()
    if case=="resextra": entries.append((path("unknown",False),layout("home",False,version,case),True))
    if case=="resnone": entries=entries[1:]
    blob=signed_zip(signer,entries)
    assert len(blob)<=16384
    return blob


def vectors(key):
    for case in ("postcard postcard2 postwide poststring postxml postclear postsecond "
                 "postcast postnull posttype postmissing postbadtext postinteger postprimitive "
                 "postindex postuninit postjoin postsplit postowner postdesc postdispatch posttouch "
                 "resdefault resvalue resindex resbool reskey resoverlap resoffset resqual "
                 "resconfig rescount resmask respackage respools resterm respath resduplicate "
                 "resvariant resforeign reswrong resabsent resraw resattr resnsattr resconstant "
                 "resposition resnamespace resmap rescompressed resalign resmissing resextra resnone").split():
        yield case,application(key,case,2 if case=="postcard2" else 1)
