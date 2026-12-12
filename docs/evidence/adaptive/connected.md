# Connected branch evidence

The [interface](../../interfaces/connected-v0.md) describes the intentionally
private transport and the [branch contract](../../tasks/adaptive-m6-m9.md)
lists the M7 acceptance journey. No external traffic or owner credentials.
These earlier tests exercise pure services in the pinned, network-disabled
Linux development compiler container. Later guest records are separate.

## Paired transport

At 05e27dfad99f285c385bca2574d5a4ffb144cb9a the isolated host ran the
35 Rust unit cases from services/connected/lib.rs with overflow checks,
warnings as errors and debug assertions, and typechecked as a no_std library.
The following commands are for the unprivileged disposable build container
only, using the reviewed build image in tools/rar-lab/adaptive/images.json,
working directory /tmp, the compiler's fixed tool paths, no network,
no mounted host paths and the bounded source tree as input.

```sh
rustc --edition 2024 -Dwarnings -Copt-level=2 -Coverflow-checks=yes -Cstrip=symbols tests/connected/reference.rs -o /tmp/reference
python3 -I -B tests/connected/reference.py | /tmp/reference
rustc --edition 2024 -Dwarnings -Copt-level=2 -Coverflow-checks=yes -Cstrip=symbols tests/connected/peer.rs -o /tmp/peer
timeout -k 2 12 python3 -I -B tests/connected/openssl.py /tmp/peer
```

All 512 public arithmetic reference cases matched. They cover low-order,
noncanonical and full-length synthetic inputs. OpenSSL 3.5.6 (7 Apr 2026)
interoperated with the RAR client and RAR server over memory BIOs, including
TLS 1.3 PSK-DHE, ChaCha20-Poly1305, application records, cross-direction
key update and a verified shutdown in both directions. The fixed secrets in
these deterministic tests must never provision guest sessions. There was no
TCP or NIC in these host-only exchanges.

Static review cleared the isolated paired profile with follow-ups. A second
42-case run checked authenticated incorrect ALPN and Finished, record limits,
crossing key updates, stale epochs, malformed Ethernet, UDP and ICMP. It
also covered retiring before writing an exhausted key update and keeping
only a short caller buffer on an application write retryable. The revised
code redacts incoming data in debug formatting and discards invalid
provisioning material before extraction. Both OpenSSL roles passed again.

The test oracle is independent of the target. It is not a specialist audit,
timing or erasure analysis, public trust service or proof for arbitrary
Internet servers. Further guardrails include an independent production
entropy source and rollback-resistant pairing storage.
