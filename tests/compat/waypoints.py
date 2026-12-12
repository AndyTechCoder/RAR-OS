"""Original two-activity test application. Assemble only documented DEX
instructions and framework calls. No installed SDK, device or app files."""
from axml import manifest
from dalvik import Dex, constant, field, invoke, result
from examples import (ACT, BUNDLE, BUTTON, CHARS, CLICK, COLUMN, CONTEXT,
                      EDITOR, METER, OBJECT, PREF, STRING, TEXT, VIEW)
from packages import signed_zip

PACKAGE="org.example.waypoints"
HOME="Lorg/example/waypoints/Home;"
DETAIL="Lorg/example/waypoints/Detail;"
INTENT="Landroid/content/Intent;"
CLASS="Ljava/lang/Class;"
EDIT="Landroid/widget/EditText;"
EDITABLE="Landroid/text/Editable;"
RESULT=["I","I",INTENT]


def number(reg,value):
    return [0x14|(reg<<8),value&65535,(value>>16)&65535]


def component(kind,version,case):
    detail=kind==DETAIL
    d=Dex(kind,ACT,[CLICK])
    box=d.field("destination",EDIT)
    if not detail:
        status=d.field("status",TEXT)
        open_button=d.field("change",BUTTON)
        if case=="waystaged":
            held=d.field("uncommitted",EDITOR)
    def call(owner,method,params,registers,out="V",reg=None,mode="virtual"):
        code=invoke(mode,d.method(owner,method,out,params),*registers)
        if reg is not None:
            code+=result(reg,out.startswith("L"))
        return code

    def widget(cls,reg=1):
        return d.new(reg,cls)+call(cls,"<init>",[CONTEXT],[reg,7],mode="direct")

    def text(value):
        return d.text(2,value)+call(TEXT,"setText",[CHARS],[1,2])

    def append():
        return call(COLUMN,"addView",[VIEW],[0,1])

    def listen():
        return call(VIEW,"setOnClickListener",[CLICK],[1,7])

    def prefs():
        return constant(4,0)+call(ACT,"getPreferences",["I"],[7,4],PREF,3)

    def save():
        return (prefs()+call(PREF,"edit",[],[3],EDITOR,3,"interface")+d.text(4,"stop")+
                call(EDITOR,"putString",[STRING,STRING],[3,4,2],EDITOR,3,"interface")+
                call(EDITOR,"commit",[],[3],"Z",3,"interface"))

    def key(value):
        return d.text(3,value)

    def put():
        return call(INTENT,"putExtra",[STRING,STRING],[0,3,2],INTENT,0)

    def status_text(s):
        return field("iget-object",1,7,status)+text(s)

    request={"wayzero":0,"waymax":65535,"wayneg":-1,"waybig":65536}.get(case,37)
    d.define(d.method(kind,"<init>"),0x10001,1,invoke("direct",d.method(ACT,"<init>"),0)+[0x0e])
    for method in ("onStart","onResume","onPause","onStop","onRestart","onDestroy"):
        body=call(ACT,method,[],[0],mode="super")
        if detail and method=="onDestroy" and case=="wayinvalid":
            body=[]
        d.define(d.method(kind,method),4,1,body+[0x0e])

    create=call(ACT,"onCreate",[BUNDLE],[7,8],mode="super")
    create+=widget(COLUMN,0)+constant(1,1)+call(COLUMN,"setOrientation",["I"],[0,1])
    create+=widget(TEXT)+text("Edit destination" if detail else "Next stop")+append()
    create+=widget(EDIT)+field("iput-object",1,7,box)
    create+=d.text(2,"Place name")+call(TEXT,"setHint",[CHARS],[1,2])
    if detail:
        create+=call(ACT,"getIntent",[],[7],INTENT,4)+key("draft")
        create+=call(INTENT,"getStringExtra",[STRING],[4,3],STRING,2)
    else:
        create+=prefs()+d.text(4,"stop")+d.text(5,"")
        create+=call(PREF,"getString",[STRING,STRING],[3,4,5],STRING,2,"interface")
    create+=call(TEXT,"setText",[CHARS],[1,2])+append()
    if detail:
        if version==3:
            create+=d.new(1,METER)+constant(2,0)+number(3,0x01010078)
            create+=call(METER,"<init>",[CONTEXT,"Landroid/util/AttributeSet;","I"],
                         [1,7,2,3],mode="direct")
            create+=constant(2,75)+call(METER,"setProgress",["I"],[1,2])+append()
        create+=widget(BUTTON)+text("Use this stop" if version==1 else "Confirm stop")+listen()+append()
        create+=widget(TEXT)+text("Go back to cancel")+append()
        if case in ("wayprivate","waystaged"):
            create+=d.text(2,"child only")+save()
        if case=="waystaged":
            # This editor is intentionally unreachable after onCreate.
            create+=d.text(2,"discarded")+prefs()+call(PREF,"edit",[],[3],EDITOR,3,"interface")
            create+=d.text(4,"stop")+call(EDITOR,"putString",[STRING,STRING],[3,4,2],EDITOR,3,"interface")
    else:
        create+=widget(BUTTON)+field("iput-object",1,7,open_button)+text("Edit stop")+listen()+append()
        create+=widget(BUTTON)+text("Save trip")+listen()+append()
        create+=widget(TEXT)+field("iput-object",1,7,status)+text("Private to this app")+append()
    create+=call(ACT,"setContentView",[VIEW],[7,0])+[0x0e]
    d.define(d.method(kind,"onCreate","V",[BUNDLE]),4,9,create)

    click=field("iget-object",1,7,box)
    click+=call(EDIT,"getText",[],[1],EDITABLE,2)+call(OBJECT,"toString",[],[2],STRING,2)
    if detail:
        click+=d.new(0,INTENT)+call(INTENT,"<init>",[],[0],mode="direct")
        if case=="waysend":
            click+=call(ACT,"startActivity",[INTENT],[7,0])
        click+=key("choice" if version==1 else "revised")+put()
        click+=constant(5,7 if case=="wayresult" else -1)+call(ACT,"setResult",["I",INTENT],[7,5,0])
        if case=="waycopy":
            click+=d.text(2,"late answer")+put()
        if case=="wayexhaust":
            for _ in range(70):
                click+=call(EDIT,"getText",[],[1],EDITABLE,2)
        click+=call(ACT,"finish",[],[7])+[0x0e]
    else:
        click+=field("iget-object",1,7,open_button)+[0x8133,("jump","save")]
        if case=="waystaged":
            click+=prefs()+call(PREF,"edit",[],[3],EDITOR,3,"interface")+d.text(4,"stop")
            click+=call(EDITOR,"putString",[STRING,STRING],[3,4,2],EDITOR,3,"interface")
            click+=field("iput-object",3,7,held)
        click+=d.new(0,INTENT)+d.literal_class(1,HOME if case=="waytarget" else DETAIL)
        click+=call(INTENT,"<init>",[CONTEXT,CLASS],[0,7,1],mode="direct")
        click+=key({"waylong":"q"*65,"wayempty":""}.get(case,"draft"))+put()
        if case=="waytwo":
            click+=key("other")+put()
        click+=number(4,request)
        opening=call(ACT,"startActivityForResult",[INTENT,"I"],[7,0,4])
        click+=opening
        if case=="waycopy":
            click+=d.text(2,"late edit")+put()
        if case=="wayrepeat":
            click+=opening
        click+=[0x0e,("label","save")]
        if case=="waystaged":
            click+=field("iget-object",3,7,held)+call(EDITOR,"commit",[],[3],"Z",3,"interface")
        else:
            click+=save()
        click+=[0x0338,("jump","off")]
        click+=status_text("Trip saved")+[0x0e,("label","off")]+status_text("Storage is off")+[0x0e]
        # The exact same parent code handles both child revisions.
        receive=call(ACT,"onActivityResult",RESULT,[7,8,9,10],mode="super")
        receive+=number(0,request)+[0x0833,("jump","wrong"),0x0938,("jump","cancel")]
        receive+=constant(0,-1)+[0x0933,("jump","wrong"),0x0a38,("jump","wrong")]
        receive+=key("choice")+call(INTENT,"getStringExtra",[STRING],[10,3],STRING,2)
        receive+=[0x0238,("jump","new")]+field("iget-object",1,7,box)
        receive+=call(TEXT,"setText",[CHARS],[1,2])+status_text("Stop updated")+[0x0e]
        receive+=[("label","new")]+key("revised")+call(INTENT,"getStringExtra",[STRING],[10,3],STRING,2)
        receive+=[0x0238,("jump","wrong")]+field("iget-object",1,7,box)
        receive+=call(TEXT,"setText",[CHARS],[1,2])+status_text("Stop confirmed")+[0x0e]
        receive+=[("label","cancel"),0x0a39,("jump","wrong")]+status_text("Kept your draft")+[0x0e]
        receive+=[("label","wrong")]+status_text("Invalid response")+[0x0e]
        d.define(d.method(kind,"onActivityResult","V",RESULT),4,11,receive)
    d.define(d.method(kind,"onClick","V",[VIEW]),1,9,click)
    return d


def application(signer,version=1,case=""):
    home=component(HOME,version,case)
    home.include(component(DETAIL,version,case))
    private=[(".Detail",False,False)]
    if case=="wayalias":
        private=[(PACKAGE+".Home",False,False)]
    if case=="wayremote":
        private=[("org.example.waypoints2.Detail",False,False)]
    if case=="waypublic":
        private=[(".Detail",True,False)]
    if case=="wayfilter":
        private=[(".Detail",False,True)]
    if case=="wayabsent":
        private=[]
    if case=="wayextra":
        private.append(("Backup",False,False))
    order={"before":private} if version==2 else {"after":private}
    xml=manifest(PACKAGE,"Waypoints",version,".Home",minimum=26,target=28,**order)
    return signed_zip(signer,[("AndroidManifest.xml",xml,True),("classes.dex",home.encode(),True)])


def vectors(key):
    for version,label in enumerate(["waypoints","waypoints2","waypoints3"],1):
        yield label,application(key,version)
    for case in ["waysend","waytarget","wayinvalid","wayalias","wayremote","waypublic","wayfilter",
                 "wayabsent","wayextra","wayzero","waymax","wayneg","waybig","wayresult",
                 "waycopy","wayrepeat","wayexhaust","waytwo","wayempty","waylong","wayprivate","waystaged"]:
        yield case,application(key,3 if case in ("wayinvalid","wayresult") else 1,case)
