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


def activity(package, progress, step):
    cls="L"+package.replace(".","/")+"/Home;"
    d=Dex(cls,ACT,[CLICK])
    value=d.field("count","I")
    display=d.field("reading",TEXT)
    if progress:
        bar=d.field("meter",METER)
    init=d.method(cls,"<init>")
    d.define(init,0x10001,1,invoke("direct",d.method(ACT,"<init>"),0)+[0x0e])
    if not progress:
        native=d.method(cls,"advance","I",["I","I"])
        d.define(native,0x10a)

    def call(owner,name,params,args,ret="V",reg=None,mode="virtual"):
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
    create=call(ACT,"onCreate",[BUNDLE],[7,8],mode="super")
    if not progress:
        create+=d.text(0,"trail")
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
        d.define(d.method(cls,name),4,1,call(ACT,name,[],[0],mode="super")+[0x0e])

    click=field("iget",0,7,value)
    if progress:
        click+=[0x00d8,0x0500]
    else:
        click+=constant(1,step)+invoke("static",native,0,1)+result(0)
    click+=field("iput",0,7,value)+field("iget-object",1,7,display)
    click+=call(INTEGER,"toString",["I"],[0],STRING,2,"static")+call(TEXT,"setText",[CHARS],[1,2])
    if progress:
        click+=field("iget-object",1,7,bar)+call(METER,"setProgress",["I"],[1,0])
    click+=preferences(1)+call(PREF,"edit",[],[1],EDITOR,1,"interface")
    click+=d.text(2,"total")+call(EDITOR,"putInt",[STRING,"I"],[1,2,0],EDITOR,1,"interface")
    click+=call(EDITOR,"commit",[],[1],"Z",1,"interface")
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


def application(key,progress=False,step=1,version=1,delta=0):
    package="org.example.pages" if progress else "org.example.trail"
    label="Reading list" if progress else "Trail log"
    permissions=() if progress else ("ACCESS_COARSE_LOCATION","POST_NOTIFICATIONS")
    xml=axml.manifest(package,label,version,".Home",permissions,not progress,minimum=26)
    dex=activity(package,progress,step)
    entries=[("AndroidManifest.xml",xml,True),("classes.dex",dex,True)]
    if not progress:
        for abi,cpu in (("x86_64",62),("arm64-v8a",183)):
            lib=shared(cpu,"Java_org_example_trail_Home_advance",delta)
            entries.append(("lib/"+abi+"/libtrail.so",lib,True))
    return signed_zip(key,entries)


def vectors(key):
    yield "trail",application(key)
    yield "trail2",application(key,step=2,version=2)
    yield "trail3",application(key,version=3,delta=2)
    yield "pages",application(key,progress=True)
