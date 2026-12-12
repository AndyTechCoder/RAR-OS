"""Original test applications expressed as direct DEX assembly.
One walk log uses a native addition method. A separate reading tracker uses
a platform progress indicator. Nothing is read from an installed SDK.
"""
import axml
from dalvik import Dex, constant, field, invoke, result
from library import shared
from packages import signed_zip

ACT="Landroid/app/Activity;"
BUNDLE="Landroid/os/Bundle;"
CONTEXT="Landroid/content/Context;"
WIDGET="Landroid/widget/"
VIEW="Landroid/view/View;"
CLICK="Landroid/view/View$OnClickListener;"
COLUMN=WIDGET+"LinearLayout;"
TEXT=WIDGET+"TextView;"
BUTTON=WIDGET+"Button;"
METER=WIDGET+"ProgressBar;"
PREF="Landroid/content/SharedPreferences;"
EDITOR="Landroid/content/SharedPreferences$Editor;"
STRING="Ljava/lang/String;"
INTEGER="Ljava/lang/Integer;"
CHARS="Ljava/lang/CharSequence;"
OBJECT="Ljava/lang/Object;"
NOTIFY="Landroid/app/NotificationManager;"
NOTICE="Landroid/app/Notification;"
CHANNEL="Landroid/app/NotificationChannel;"
BUILDER="Landroid/app/Notification$Builder;"
LOCATION="Landroid/location/Location;"
LOCATOR="Landroid/location/LocationManager;"


def activity(package, progress, step,case=""):
    cls="L"+package.replace(".","/")+"/Home;"
    d=Dex(cls,ACT,[TEXT if case=="badface" else CLICK])
    value=d.field("count","Z" if case=="narrow" else "I")
    display=d.field("reading",TEXT)
    if progress:
        bar=d.field("meter",METER)
    init=d.method(cls,"<init>")
    d.define(init,0x10001,1,invoke("direct",d.method(ACT,"<init>"),0)+[0x0e])
    if not progress:
        native=d.method(cls,"advance","I",["I","I"])
        d.define(native,0x10a)

    def call(owner,name,params,args,ret="V",reg=None,mode="virtual"):
        if case=="badkind" and name=="setText":
            mode="interface"
        if case=="badsig" and name=="setText":
            params=[STRING]
        out=invoke(mode,d.method(owner,name,ret,params),*args)
        if reg is not None:
            assert ret!="V"
            out+=result(reg,ret.startswith("L"))
        return out

    def make(kind,reg):
        return d.new(reg,kind)+call(kind,"<init>",[CONTEXT],[reg,7],mode="direct")

    def label(kind,caption):
        return make(kind,1)+d.text(2,caption)+call(TEXT,"setText",[CHARS],[1,2])

    def add(child):
        return call(COLUMN,"addView",[VIEW],[0,child])

    def preferences(reg):
        return constant(4,0)+call(ACT,"getPreferences",["I"],[7,4],PREF,reg)

    # p0 is v7 and p1 is v8. Use a normal invoke-super for every overridden
    # Android lifecycle method. All application logic stays in the DEX.
    create=[] if case=="nosuper" else call(ACT,"onCreate",[BUNDLE],[7,8],mode="super")
    if not progress:
        create+=d.text(0,"alternate" if case=="badload" else "trail")
        create+=call("Ljava/lang/System;","loadLibrary",[STRING],[0],mode="static")
    create+=preferences(0)+d.text(1,"total")+constant(2,0)
    create+=call(PREF,"getInt",[STRING,"I"],[0,1,2],"I",3,"interface")
    create+=field("iput",3,7,value)
    create+=make(COLUMN,0)+constant(1,1)+call(COLUMN,"setOrientation",["I"],[0,1])
    create+=label(TEXT,"Pages read" if progress else "Miles this week")+add(1)
    create+=make(TEXT,1)+field("iput-object",1,7,display)
    create+=call(INTEGER,"toString",["I"],[3],STRING,2,"static")+call(TEXT,"setText",[CHARS],[1,2])
    create+=[0x0315,0x4228]+call(TEXT,"setTextSize",["F"],[1,3])+add(1)
    if progress:
        # Horizontal style via the normal three-argument constructor.
        create+=d.new(1,METER)+[0x0212,0x0314,0x0078,0x0101]
        create+=call(METER,"<init>",[CONTEXT,"Landroid/util/AttributeSet;","I"],[1,7,2,3],mode="direct")
        create+=field("iput-object",1,7,bar)+constant(2,100)
        create+=call(METER,"setMax",["I"],[1,2])
        create+=field("iget",2,7,value)+call(METER,"setProgress",["I"],[1,2])+add(1)
    create+=label(BUTTON,"Read 5 pages" if progress else ("Add a mile" if step==1 else "Add 2 miles"))
    create+=call(VIEW,"setOnClickListener",[CLICK],[1,7])+add(1)
    if progress:
        create+=label(TEXT,"Goal  100 pages")+add(1)
    else:
        create+=label(TEXT,"Location off")
        create+=d.text(2,"android.permission.ACCESS_COARSE_LOCATION")
        create+=call(ACT,"checkSelfPermission",[STRING],[7,2],"I",2)
        create+=[0x0239,("jump","showLocation")]
        create+=d.text(2,"location")+call(ACT,"getSystemService",[STRING],[7,2],OBJECT,2)
        create+=[0x021f,("type",LOCATOR)]+d.text(3,"network")
        create+=call(LOCATOR,"getLastKnownLocation",[STRING],[2,3],LOCATION,2)
        create+=[0x0238,("jump","showLocation")]+d.text(2,"Approximate location available")
        create+=call(TEXT,"setText",[CHARS],[1,2])
        create+=[("label","showLocation")]+add(1)
    create+=call(ACT,"setContentView",[VIEW],[7,0])+[0x0e]
    d.define(d.method(cls,"onCreate","V",[BUNDLE]),4,9,create)
    for name in ("onStart","onResume","onPause","onStop","onDestroy"):
        if case=="afterpause" and name in ("onStop","onDestroy"):
            event=call(ACT,name,[],[3],mode="super")
            event+=d.text(0,"android.permission.ACCESS_COARSE_LOCATION")
            event+=call(ACT,"checkSelfPermission",[STRING],[3,0],"I",0)
            event+=[0x0039,("jump","done")]
            event+=d.text(0,"location")+call(ACT,"getSystemService",[STRING],[3,0],OBJECT,0)
            event+=[0x001f,("type",LOCATOR)]+d.text(1,"network")
            event+=call(LOCATOR,"getLastKnownLocation",[STRING],[0,1],LOCATION,0)
            d.define(d.method(cls,name),4,4,event+[("label","done"),0x0e])
        else:
            d.define(d.method(cls,name),4,1,call(ACT,name,[],[0],mode="super")+[0x0e])

    click=field("iget",0,7,value)
    if progress:
        click+=[0x00d8,0x0500]
    else:
        if case=="jniloop":
            click+=[("label","again")]
        click+=constant(1,step)+invoke("static",native,0,1)+result(0)
        if case=="jniloop":
            click+=[0x0139,("jump","again")]
    if case=="divide":
        click+=[0x00db,0]
    if case=="exhaust":
        helper=d.method(cls,"repeat")
        d.define(helper,0x0a,1,invoke("static",helper)+[0x0e])
        click+=invoke("static",helper)
    click+=field("iput",0,7,value)+field("iget-object",1,7,display)
    click+=call(INTEGER,"toString",["I"],[0],STRING,2,"static")+call(TEXT,"setText",[CHARS],[1,2])
    if progress:
        click+=field("iget-object",1,7,bar)+call(METER,"setProgress",["I"],[1,0])
    if case=="commitloop":
        click+=[("label","commitAgain")]
    click+=preferences(1)+call(PREF,"edit",[],[1],EDITOR,1,"interface")
    click+=d.text(2,"total")+call(EDITOR,"putInt",[STRING,"I"],[1,2,0],EDITOR,1,"interface")
    click+=call(EDITOR,"commit",[],[1],"Z",1,"interface")
    if case=="commitloop":
        click+=[0x0139,("jump","commitAgain")]
    click+=[0x0138,("jump","finishClick")]
    if not progress:
        click+=d.text(1,"android.permission.POST_NOTIFICATIONS")
        click+=call(ACT,"checkSelfPermission",[STRING],[7,1],"I",1)
        click+=[0x0139,("jump","finishClick")]
        click+=d.text(1,"notification")+call(ACT,"getSystemService",[STRING],[7,1],OBJECT,1)
        click+=[0x011f,("type",NOTIFY)]+d.new(2,CHANNEL)
        click+=d.text(3,"walk")+d.text(4,"Walking log")+constant(5,3)
        click+=call(CHANNEL,"<init>",[STRING,CHARS,"I"],[2,3,4,5],mode="direct")
        click+=call(NOTIFY,"createNotificationChannel",[CHANNEL],[1,2])
        click+=d.new(2,BUILDER)+call(BUILDER,"<init>",[CONTEXT,STRING],[2,7,3],mode="direct")
        click+=[0x0314,0x009b,0x0108]+call(BUILDER,"setSmallIcon",["I"],[2,3],BUILDER,2)
        click+=d.text(3,"Walking log")+call(BUILDER,"setContentTitle",[CHARS],[2,3],BUILDER,2)
        click+=d.text(3,"Distance saved")+call(BUILDER,"setContentText",[CHARS],[2,3],BUILDER,2)
        click+=call(BUILDER,"build",[],[2],NOTICE,2)+constant(3,7)
        click+=call(NOTIFY,"notify",["I",NOTICE],[1,3,2])
    click+=[("label","finishClick"),0x0e]
    d.define(d.method(cls,"onClick","V",[VIEW]),1,9,click)
    return d.encode()


def application(key,progress=False,step=1,version=1,delta=0,case=""):
    package="org.example.pages" if progress else "org.example.trail"
    label="Reading list" if progress else "Trail log"
    permissions=() if progress else ("ACCESS_COARSE_LOCATION","POST_NOTIFICATIONS")
    xml=axml.manifest(package,label,version,".Home",permissions,not progress,minimum=26)
    dex=activity(package,progress,step,case)
    entries=[("AndroidManifest.xml",xml,True),("classes.dex",dex,True)]
    if not progress:
        for abi,cpu in (("x86_64",62),("arm64-v8a",183)):
            wrong=case=="nosymbol" or (case=="dormant" and cpu==183)
            lib=shared(cpu,"Java_org_example_trail_Home_"+("altered" if wrong else "advance"),delta)
            entries.append(("lib/"+abi+"/libtrail.so",lib,True))
    return signed_zip(key,entries)


def vectors(key):
    yield "trail",application(key)
    yield "trail2",application(key,step=2,version=2)
    yield "trail3",application(key,version=3,delta=2)
    yield "pages",application(key,progress=True)
    yield "pocket",pocket(key)
    yield "pocket2",pocket(key,"send")
    for sample in ("direct","context","stored","mime","action","key","surplus","nested",
                   "twice","fault","mutable","none","boot","owner","kind","line","null","finish"):
        yield "send"+sample,pocket(key,sample)
    for case in ("jniloop","commitloop","afterpause"):
        yield case,application(key,case=case)
    yield "dormant",application(key,case="dormant")
    for case in ("badface","badkind","badsig","narrow","nosuper","divide","exhaust","nosymbol","badload"):
        yield case,application(key,progress=case not in ("nosymbol","badload"),case=case)



def pocket(key,share=None):
    # An editable card with two actual content views, a save callback and
    # an application-defined back stack. No native code or mobile rights.
    name="org.example.card"
    cls="Lorg/example/card/Home;"
    edit="Landroid/widget/EditText;"
    editable="Landroid/text/Editable;"
    d=Dex(cls,ACT,[CLICK])
    first=d.field("first",COLUMN)
    box=d.field("box",edit)
    second=d.field("second",COLUMN)
    display=d.field("display",TEXT)
    status=d.field("status",TEXT)
    active=d.field("page","I")
    intent="Landroid/content/Intent;"
    if share=="stored":
        saved=d.field("outbox",intent)

    def method(owner,label,params,regs,out="V",reg=None,kind="virtual"):
        body=invoke(kind,d.method(owner,label,out,params),*regs)
        if reg is not None:
            body+=result(reg,out.startswith("L"))
        return body

    def widget(kind,reg):
        return d.new(reg,kind)+method(kind,"<init>",[CONTEXT],[reg,7],kind="direct")

    def column(destination):
        return (widget(COLUMN,0)+constant(1,1)+method(COLUMN,"setOrientation",["I"],[0,1])+
                field("iput-object",0,7,destination))

    def append():
        return method(COLUMN,"addView",[VIEW],[0,1])

    def text(value):
        return d.text(2,value)+method(TEXT,"setText",[CHARS],[1,2])

    def content():
        return method(ACT,"setContentView",[VIEW],[7,0])

    def prefs():
        return constant(4,0)+method(ACT,"getPreferences",["I"],[7,4],PREF,3)

    init=invoke("direct",d.method(ACT,"<init>"),0)+[0x0e]
    d.define(d.method(cls,"<init>"),0x10001,1,init)

    create=method(ACT,"onCreate",[BUNDLE],[7,8],kind="super")+column(first)
    create+=widget(TEXT,1)+text("One thing to remember")+append()
    create+=widget(edit,1)+field("iput-object",1,7,box)
    create+=d.text(2,"Write your card")+method(TEXT,"setHint",[CHARS],[1,2])
    create+=prefs()+d.text(4,"card")+d.text(5,"")
    create+=method(PREF,"getString",[STRING,STRING],[3,4,5],STRING,2,"interface")
    create+=method(TEXT,"setText",[CHARS],[1,2])+append()
    create+=widget(BUTTON,1)+text("Save card")+method(VIEW,"setOnClickListener",[CLICK],[1,7])+append()
    create+=widget(TEXT,1)+field("iput-object",1,7,status)+text("Private to this app")+append()
    create+=content()+column(second)
    create+=widget(TEXT,1)+text("Saved card")+append()
    create+=widget(TEXT,1)+field("iput-object",1,7,display)+append()
    create+=widget(TEXT,1)+text("Back to edit")+append()
    send=[]
    if share:
        create+=widget(BUTTON,1)+text("Share card")+method(VIEW,"setOnClickListener",[CLICK],[1,7])+append()
        # The release uses a standard intent and a distinct chooser object.
        # Other signed variants exercise the API boundary, not the catalog.
        action="android.intent.action."+("VIEW" if share=="action" else "SEND")
        mime="image/png" if share=="mime" else "text/plain"
        extra="android.intent.extra."+("STREAM" if share=="key" else "TEXT")
        def fluent(name,params,regs):
            return method(intent,name,params,[0]+regs,intent,0)
        def put(ty=STRING):
            return fluent("putExtra",[STRING,ty],[3,2])
        create_message=d.new(0,intent)
        if share in ("direct","context"):
            create_message+=method(intent,"<init>",[],[0],kind="direct")
            create_message+=d.text(1,action)+fluent("setAction",[STRING],[1])*2
        else:
            create_message+=d.text(1,action)+method(intent,"<init>",[STRING],[0,1],kind="direct")
        if share!="none":
            create_message+=d.text(1,mime)+fluent("setType",[STRING],[1])
        create_message+=d.text(3,extra)
        if share in ("boot","stored","line"):
            create_message+=d.text(2,"North\nSouth" if share=="line" else "Ready")
        elif share=="mutable":
            create_message+=field("iget-object",1,7,box)+method(edit,"getText",[],[1],editable,2)
        elif share=="null":
            create_message+=constant(2,0)
        else:
            create_message+=field("iget-object",1,7,box)
            create_message+=method(edit,"getText",[],[1],editable,2)+method(OBJECT,"toString",[],[2],STRING,2)
        if share in ("direct","surplus"):
            create_message+=d.text(2,"Replaced")+put()+d.text(3,extra if share=="direct" else "arbitrary")
            create_message+=field("iget-object",1,7,box)
            create_message+=method(edit,"getText",[],[1],editable,2)+method(OBJECT,"toString",[],[2],STRING,2)
        create_message+=put(CHARS if share in ("context","mutable","send") else STRING)
        if share not in ("direct","context"):
            create_message+=constant(4,0) if share=="stored" else d.text(4,"Caller title")
            def wrap(inner):
                return method(intent,"createChooser",[intent,CHARS],[inner,4],intent,5,"static")
            create_message+=wrap(0)
            if share=="nested":
                create_message+=wrap(5)
            outgoing=5
        else:
            outgoing=0
        owner={"send":cls,"context":CONTEXT,"owner":VIEW}.get(share,ACT)
        launch=method(owner,"startActivity",[intent],[7,outgoing],kind="direct" if share=="kind" else "virtual")
        if share=="stored":
            create+=create_message+field("iput-object",5,7,saved)
            send+=field("iget-object",5,7,saved)+launch
        elif share=="boot":
            create+=create_message+launch
        else:
            send+=create_message+launch
        if share=="twice":
            send+=launch
        if share=="finish":
            send+=method(ACT,"finish",[],[7])
        if share in ("context","direct","fault"):
            send+=d.text(2,"After dispatch")+put()
            if share=="fault":
                send+=d.text(1,"application/octet-stream")+fluent("setType",[STRING],[1])
    create+=[0x0e]
    d.define(d.method(cls,"onCreate","V",[BUNDLE]),4,9,create)

    click=field("iget-object",1,7,box)
    click+=method(edit,"getText",[],[1],editable,2)+method(OBJECT,"toString",[],[2],STRING,2)
    click+=prefs()+method(PREF,"edit",[],[3],EDITOR,3,"interface")+d.text(4,"card")
    click+=method(EDITOR,"putString",[STRING,STRING],[3,4,2],EDITOR,3,"interface")
    click+=method(EDITOR,"commit",[],[3],"Z",3,"interface")+[0x0338,("jump","denied")]
    click+=field("iget-object",1,7,display)+method(TEXT,"setText",[CHARS],[1,2])
    click+=constant(4,1)+field("iput",4,7,active)+field("iget-object",0,7,second)+content()+[0x0e]
    click+=[("label","denied")]+field("iget-object",1,7,status)+text("Storage is off")+[0x0e]
    if share and send:
        start=field("iget",0,7,active)+[0x0038,("jump","store")]
        click=start+send+[0x0e,("label","store")]+click
    d.define(d.method(cls,"onClick","V",[VIEW]),1,9,click)

    back=field("iget",0,7,active)+[0x0038,("jump","end")]
    back+=constant(0,0)+field("iput",0,7,active)+field("iget-object",0,7,first)+content()+[0x0e]
    back+=[("label","end")]+method(ACT,"finish",[],[7])+[0x0e]
    d.define(d.method(cls,"onBackPressed"),1,8,back)

    xml=axml.manifest(name,"Pocket card",2 if share else 1,".Home",minimum=26)
    return signed_zip(key,[("AndroidManifest.xml",xml,True),("classes.dex",d.encode(),True)])
