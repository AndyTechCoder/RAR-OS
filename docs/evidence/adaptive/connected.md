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

## Integrated model

The 50-case suite included a deterministic two-way 512 KiB per direction
transfer across repeated ring wraps, lost segments and ACKs, duplicates,
out-of-order packets, sequence wrap, a full receive window, a lost window
update, half close and a repeated final FIN. Correctness requires exact
lengths, all bytes, acknowledgement counters and closure. An initial DHCP
negative test accepted a nonzero boot-server field because the client
ignored it. The private profile now rejects it and unused boot fields.
All 56 cases including renew, rebind, lease loss, compressed name handling,
resolver identity and redirection passed.

The 66-case suite adds foreground and account races, notification
replacement and quota, approximate and precise fixes, stale users, signer
and origin separation, upgrade attenuation, and mutation of every signed
request and reply byte. At integration, both sign-in and transfer permissions
must remain live through delivery. The pending login only becomes available
to its caller after the matching authenticated close and receipt.

The 69-case run tested two full RAR stacks over a deterministic in-memory
Ethernet queue. Seven payload sizes from 1 through 16384 bytes arrived with
one acceptor call each. A separate 12288-byte transfer recovered from loss,
reordering and duplication. Wrong PSK, modified and replayed TLS records
with correct lower checksums, revoked sign-in, failed acceptance, lost
receipt, cancellation, timeout and ingress-budget exhaustion all failed
closed. The tests do not supply a virtual device or a physical network.

Static review of 821368e identified that an application transfer could be
polled against a second authorized link and that early retirement could
skip the TCP quiet interval. It also found that losing the location provider
forgot the sample watermark. The revised 70-case suite binds each operation
to one broker-minted identifier, claims the receiver once and only spends
sign-in consent after checking the matching live link. A second valid link
cannot adopt cancelled work. The test loses the final ACK and requires a
FIN retransmission and the whole 200-tick quiet interval before completion.
Provider outages preserve the latest measurement time. Each app-facing
broker view now consumes itself in one synchronous dispatch. The wire caps
match the documented lab limits. Eleven common scheduler and authority
tests passed, including failure on either participant's death.

## Two virtual boards

[Verified evidence](pair.json) for source and reviewed controller
ac9976855ed8bc80baa035647b091af668b1229c. Controller file SHA-256
d506326a31304c95e47441227f6a2b08e57f86abde926aa5fa53420e8ecc89ae.
Use the [external bootstrap](../../../tools/rar-lab/adaptive/README.md)
with those pins, scenario pair, arm64 and then x86_64 as the sender.
Run the independent verifier against both run directories. All four copies
of each ISA artifact matched. The execution environment is disposable
Codex cloud. These results do not depend on a Mac or physical device.

| Sender | Receiver | Sender ticks | Receiver ticks | Recovered | Fresh read |
| --- | --- | ---: | ---: | ---: | --- |
| ARM64 virtio | x86-64 NE2000 | 322 | 323 | 1 | Exact |
| x86-64 NE2000 | ARM64 virtio | 325 | 323 | 1 | Exact |

Both tests sent an 11,880-byte UTF-8 Notes document with a fresh sender
challenge and 512 samples. Each trace contained 27 forward and 19 reverse
frames, including DHCP, ARP, ICMP echo, DNS and TCP. The relay independently
checked addresses, transport checksums and boundaries. It dropped a large
data segment, duplicated a later segment and observed the same sequence,
byte count and payload digest again. Both receivers observed four
out-of-order segments. The sender's application receipt included the
receiver's own challenge after authenticated acceptance, local volume
commit, rekey and bilateral shutdown. The times include one induced
retransmission and the mandatory two-second quiet interval. These figures
are 10 ms guest ticks on TCG, not physical performance measurements.

A third machine with no NIC in each test mounted the receiving data disk
and checked the file. Its disk hash stayed unchanged. Python independently
derived the expected document and all three document digests matched.
The scanner checked for selected contiguous clear markers in individual
frames. This cannot establish absence of all disclosures. The QMP frames
showed distinct sender and receiver alerts. No fixture traffic or signing
material is a production enrollment.

Review before activation caught an incorrect TCP data offset in the
controller. The new tests include a no-payload SYN and a known payload
length and hash. The guest review led to pre-owner account-switch testing,
erasure on exit and timeout, and an explicit uncertain outcome after a lost
receipt. The 72-case connected host suite and 12 scheduler checks passed,
as did 12 driver cases, six lab control tests and 55 workspace tests.
The coordinator test checks one commit despite a lost reply. Later shell
diagnostics print the uncertain outcome separately from definitive failure.

Connected coverage is the private point-to-point profile and a controlled
test provider. No WAN routing, public resolver access, Wi-Fi radio, physical
sensor, manufacturer attestation, push gateway, commercial login, public
certificate infrastructure or hardware key storage was exercised.

## Reviewing nearby notes on both screens

[First interactive run](nearby-first.json) and [both directions with eight
outcomes each](nearby.json) exercise the [two decisions](../../interfaces/paired-review-v0.md).
The full matrix uses source and reviewed controller
53c57d6444c3de913a9e0c2bc30f98ba68fef8a7, controller SHA-256
15af69f6150d595986b2233f74200017092a39ac3e4c39e4c97c0bc9fcfbb3fb
and reference renderer SHA-256
7a1e895dd91ed20bfac998481cc73ecd7838a38ec0ea96f381d98859952b4b81.
[Reproduction steps](../../../tools/rar-lab/adaptive/README.md) include
the eight fixed profiles. Rebuild twice per ISA, check the build outputs,
then compare the actual RGB readbacks with independently selected scenes
for each sender challenge.

Each row ran once with each board sending. Wire counts happened to match
across directions. Counts include losses and withheld datagrams. Each of
the 16 runs includes a third, fresh guest with no NIC. It reads the same
receiver disk and must leave it byte-for-byte unchanged.

| Profile | Frames each way | Views per run | Fresh generation | Observed result |
| --- | ---: | ---: | ---: | --- |
| pair | 29 / 21 | 9 | 3 | Exact copy and authenticated receipt |
| decline | 12 / 13 | 9 | 2 | Declined after authentication |
| offline | 0 / 0 | 5 | 2 | No adapter authorization |
| localtimeout | 0 / 0 | 4 | 2 | Initial questions timed out |
| offertimeout | 9 / 9 | 7 | 2 | Copy proposal timed out |
| silent | 4 / 0 | 6 | 2 | All discovery requests withheld |
| unpaired | 11 / 7 | 6 | 2 | TLS failed before authorization to copy |
| lostreceipt | 31 / 27 | 9 | 3 | Stored once, delivery uncertain |

All 110 views matched. The guest rejected 20 stale decisions. On both
successful runs the relay lost one large segment, passed two later
segments, duplicated one and saw one retransmission. Each receiver
recorded five out-of-order arrivals. The ARM64 sender and x86-64 receiver
measured 339 and 342 ticks respectively at 100 Hz. In reverse the figures
were 336 and 333. In each lost-receipt test the relay withheld ten return
frames after the receiver's durable commit. The sender reported uncertainty
and the fresh reader found one exact 11,880-byte document. No other
negative case reached the large-payload path or advanced the journal.

The first offline audit assumed both ends announced the start of a TLS
handshake on a mismatched pairing. The receiver can process the final TCP
ACK and reject the binder in one batch before reporting the intermediate
state. Both traces ended at Connecting on the receiver. The corrected
audit checks the complete allowed sequences per role, the receiver's
secure failure, sender timeout, absence of Online, wire counters, scene
and unchanged storage. Pure tests reject incomplete discovery, missing
client handshake, repeated progress and any online transition in this case.

Review before running this matrix closed three gaps. Bind the transfer
to the accepted offer, bound the unanswered decision while the link stays
live and wait for the worker to exit before clearing shared scratch. The
relay must also find both queues empty after retirement. These observations
apply to the isolated paired-note protocol and disposable test enrollment.

## A saved card from one device to another

[Forwarding records](forwarding.json) cover the [saved note
contract](../../interfaces/notes-nearby-v0.md) at guest
7282692903399e705cc8269f62a891e02d09642c. The independently reviewed
controller was 5b1581e76329503ea6a0299187786e84210e6f83, SHA-256
0980220abe6fa8a1ea6d2c077ef5e1560fb5ca239d4741fe2b6082bf9548763b.
The native scene reference SHA-256 was
95837a716a8e23fb5254a1fafd9368f0d56a30b91d7b63cfabe0ecc0ce279940.

Each row below ran twice, with the boards exchanging roles. Each run
built the optional writer, native sender and native peer twice. Each
writer used a foreign-ISA Pocket card release to share a synthetic draft
into Notes. A new, native-only sender mounted the same disk read-only,
chose the current note and asked for permission to connect. The receiver
used a separate volume. A fourth, independent boot checked that volume
read-only after both guests retired. Only the two middle boots had NICs,
connected exclusively to the private relay. The original 14-byte text
contained a multibyte character and a challenge unique to the first boot.

| Scenario | Frames from ARM64 sender / peer | From x86-64 sender / peer | Final receiver generation |
| --- | ---: | ---: | ---: |
| forward | 15 / 14 | 15 / 14 | 3 |
| refuse | 12 / 13 | 13 / 13 | 2 |
| withdraw | 0 / 0 | 0 / 0 | 2 |

All 24 boots passed. All 30 writer and 50 native screen readbacks
matched the reference. The paired sessions rejected 14 stale actions.
The two successful transfers took 226 / 227 ticks and 234 / 233 ticks
respectively on the sender / receiver at 100 Hz. These include waiting
for the review actions. Each fresh reader found the intended byte
sequence once. The original disk remained unchanged across the native
session. See [the guest screens](screens/README.md#sharing-a-saved-note).

In each connected run, the relay observed client TLS record lengths 203,
58 and 66 before releasing the receiver's decision. Acceptance added 194,
27, 36 and 24. Refusal added only the 24-byte close. A synthetic
challenge-bound measurement on the receiving side also matched the exact
refused offer in both runs. Refusal never changed the destination and
withdrawal produced zero wire traffic. The relay records its own
observations and cannot timestamp a guest's private queues. The refusal
measurement is restricted to the synthetic lab. It would be unsafe for
low-entropy personal text. No third-party application received network
authority or supplied a destination.
