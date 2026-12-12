"""Independent, variable-time integer reference, RFC 7748 and RFC 5869.

Only synthetic public test inputs. Not part of either guest implementation.
"""
from hashlib import sha256
import hmac
import sys


def ladder(secret, peer):
    p = 2 ** 255 - 19
    scalar = 2 ** 254 | (int.from_bytes(secret, "little") & (2 ** 254 - 8))
    x = (int.from_bytes(peer, "little") % 2 ** 255) % p
    near, far = (1, 0), (x, 1)
    for digit in bin(scalar)[2:]:
        a, b = near
        c, d = far
        cross = ((a + b) * (c - d)) % p
        parallel = ((a - b) * (c + d)) % p
        added = (pow(cross + parallel, 2, p), x * pow(cross - parallel, 2, p) % p)
        u, v = near if digit == "0" else far
        # Montgomery double, written directly from the projective rational map.
        doubled = (pow(u * u - v * v, 2, p), (4 * u * v * (u * u + 486662 * u * v + v * v)) % p)
        near, far = (doubled, added) if digit == "0" else (added, doubled)
    result = (near[0] * pow(near[1], p - 2, p)) % p
    return result.to_bytes(32, "little")


for i in range(512):
    k = sha256(b"fixture key" + i.to_bytes(2, "little")).digest()
    peer = sha256(b"fixture u" + i.to_bytes(2, "little")).digest()
    if i < 32:
        peer = i.to_bytes(32, "little")
    elif i < 64:
        peer = (2 ** 255 - 64 + i).to_bytes(32, "little")
    elif i < 96:
        peer = (2 ** 256 - 96 + i).to_bytes(32, "little")
    y = ladder(k, peer)
    mac = hmac.digest(k, peer + y, "sha256")
    block = hmac.digest(k, peer + y + mac + b"\x01", "sha256")
    sys.stdout.buffer.write(k + peer + y + mac + block)
