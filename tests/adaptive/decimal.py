"""Pure host oracle, no access to guest or implementation."""
from fractions import Fraction
from random import Random

rng=Random(0x43555256)


def text(v,places):
    sign="-" if v<0 else ""
    digits=str(abs(v)).rjust(places+1,"0")
    if places:
        return sign+digits[:-places]+"."+digits[-places:]
    return sign+digits


def decimal(n):
    # Python rounds rational halves to even without using binary floats.
    whole=round(n*10**6)
    value=text(whole,6).rstrip("0").rstrip(".")
    if len(value.replace(".","").lstrip("-"))>12:
        return None
    return value


def operand():
    n=rng.randrange(1,13)
    p=rng.randrange(0,min(n,7))
    return text(rng.randrange(-10**n+1,10**n),p)


def result(a,op,b,pct):
    if pct:
        b=decimal(b*(a if op in "+-" else 1)/100)
        if b is None:
            return "range"
        b=Fraction(b)
    if op=="/" and not b:
        return "zero"
    r={"+":lambda:a+b, "-":lambda:a-b, "*":lambda:a*b, "/":lambda:a/b}[op]()
    return decimal(r) or "range"


for i in range(32000):
    x,y=operand(),operand()
    op="+-*/"[i%4]
    pct=i%8>=4
    keys=x.replace("-","~")+op+y.replace("-","~")+("%" if pct else "")+"="
    print(keys,result(Fraction(x),op,Fraction(y),pct))
