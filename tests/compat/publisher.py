"""Deterministic public test identity. No file, device, or credential input.
These numbers and their private factors are public fixtures, unsuitable for trust.
The implementation reviewed by the guest runs only public-key operations.
"""
from hashlib import sha256, shake_256
from math import gcd


def candidate(label):
    # Fixed public test factors for every reproduction, independent of cwd.
    n = int.from_bytes(shake_256(b"RAR lab certificate, public test " + label).digest(128), "big")
    n |= (3 << 1022) | 1
    while gcd(n-1, 65537) != 1 or not probable_prime(n):
        n += 2
    assert n.bit_length() == 1024
    return n


def probable_prime(n):
    if any(n % k == 0 for k in range(3, 1200, 2)):
        return False
    d = n-1
    while d % 2 == 0:
        d //= 2
    for a in (2,3,5,7,11,13,17,19,23,29,31,37,41,43,47,53,59,61,
              67,71,73,79,83,89,97,101,103,107,109,113,127,131):
        k, v = d, pow(a,d,n)
        if v in (1,n-1):
            continue
        while k < n-1 and v != n-1:
            v = v*v % n
            k *= 2
        if v != n-1:
            return False
    return True


def der(tag, data):
    size = len(data)
    if size < 128:
        length = bytes([size])
    else:
        raw = size.to_bytes((size.bit_length()+7)//8,"big")
        length = bytes([128+len(raw)]) + raw
    return bytes([tag])+length+data


def seq(*fields):
    return der(48, b"".join(fields))


def integer(n):
    return der(2, n.to_bytes((n.bit_length()+8)//8,"big"))


def bits(data):
    return der(3,b"\0"+data)


SHA256_RSA = bytes.fromhex("300d06092a864886f70d01010b0500")
RSA = bytes.fromhex("300d06092a864886f70d0101010500")


class Fixture:
    def __init__(self):
        a,b = candidate(b"left"),candidate(b"right")
        self.n = a*b
        self.exp = pow(65537,-1,(a-1)*(b-1))
        self.public = seq(RSA,bits(seq(integer(self.n),integer(65537))))
        name = seq(der(49,seq(der(6,bytes.fromhex("550403")),der(12,b"RAR laboratory test only"))))
        period = seq(der(23,b"260101000000Z"),der(23,b"490101000000Z"))
        body = seq(der(0xa0,integer(2)),integer(20261212),SHA256_RSA,name,period,name,self.public)
        self.certificate = seq(body,SHA256_RSA,bits(self.sign(body)))
        self.identity = sha256(self.certificate).digest()

    def sign(self, data):
        info = bytes.fromhex("3031300d060960864801650304020105000420")+sha256(data).digest()
        plain = int.from_bytes(b"\0\1"+b"\xff"*(253-len(info))+b"\0"+info,"big")
        signature = pow(plain,self.exp,self.n)
        assert pow(signature,65537,self.n)==plain
        return signature.to_bytes(256,"big")


def vectors(key):
    yield "leaf", key.certificate
    yield "spki", key.public
    yield "pinned", key.identity
    yield "signature", key.sign(b"RAR test assertion v0")
