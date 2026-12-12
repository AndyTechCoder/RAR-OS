"""Independent TLS 1.3 oracle inside the offline compiler only.

The endpoints have no sockets. Python MemoryBIO uses the pinned development
image's OpenSSL. Its standard library PSK API needs Python 3.13 or later.
"""
import ssl
import subprocess
import sys


def require(good, detail):
    if not good:
        raise ValueError(detail)


def scenario(program, server):
    ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER if server else ssl.PROTOCOL_TLS_CLIENT)
    ctx.minimum_version = ctx.maximum_version = ssl.TLSVersion.TLSv1_3
    ctx.set_ecdh_curve("X25519")
    ctx.set_alpn_protocols(["rar-link/1"])
    # The only authentication mechanism for this profile is an external PSK.
    identity = "Device01Service2"
    if server:
        ctx.num_tickets = 0
        ctx.set_psk_server_callback(lambda peer: bytes([19]) * 32 if peer == identity else b"")
    else:
        ctx.check_hostname = False
        ctx.verify_mode = ssl.CERT_NONE
        ctx.set_psk_client_callback(lambda hint: (identity, bytes([19]) * 32))
    inbox, outbox = ssl.MemoryBIO(), ssl.MemoryBIO()
    endpoint = ctx.wrap_bio(inbox, outbox, server_side=server)
    peer = subprocess.Popen([program, "client" if server else "server"],
                            stdin=subprocess.PIPE, stdout=subprocess.PIPE)

    def transfer():
        length = peer.stdout.read(2)
        require(len(length) == 2, "missing RAR flight")
        n = int.from_bytes(length, "big")
        require(n <= 4117, "oversize response")
        msg = peer.stdout.read(n)
        require(len(msg) == n, "short RAR flight")
        if n:
            inbox.write(msg)

    def send(msg):
        peer.stdin.write(msg)
        peer.stdin.flush()

    try:
        transfer()
        complete = False
        for _ in range(10):
            try:
                endpoint.do_handshake()
                complete = True
            except ssl.SSLWantReadError:
                pass
            payload = outbox.read()
            while payload:
                require(len(payload) >= 5, "short peer header")
                end = 5 + int.from_bytes(payload[3:5], "big")
                require(end <= min(len(payload), 4117), "peer record size")
                send(payload[:end])
                transfer()
                payload = payload[end:]
            if complete:
                break
        require(complete, "handshake stalled")
        require(endpoint.selected_alpn_protocol() == "rar-link/1", "application protocol")
        require(endpoint.version() == "TLSv1.3" and
                endpoint.cipher()[0] == "TLS_CHACHA20_POLY1305_SHA256", "cipher")
        endpoint.write(b"an independent reference")
        send(outbox.read())
        transfer()
        require(endpoint.read() == b"sent by RAR OS", "first response")
        endpoint.write(b"after key update")
        send(outbox.read())
        transfer()
        require(endpoint.read() == b"", "close alert")
        endpoint.unwrap()
        send(outbox.read())
        peer.stdin.close()
        require(peer.wait(timeout=2) == 0 and not peer.stdout.read(1), "peer failure")
        print("RAR", "client" if server else "server", "handshake, data, key update and close verified")
    finally:
        if peer.poll() is None:
            peer.kill()
            peer.wait(timeout=2)
        peer.stdout.close()
        peer.stdin.close()


if __name__ == "__main__":
    print(ssl.OPENSSL_VERSION, flush=True)
    for is_server in (True, False):
        scenario(sys.argv[1], is_server)
