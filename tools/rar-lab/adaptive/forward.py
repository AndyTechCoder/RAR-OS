"""Offline app writer -> native Notes -> paired RAR -> fresh native reader.

Appended only to the locked launch program. The new gate observes lengths
of the closed test stream. No key, ciphertext or clear data is returned.
"""


class ForwardRelay(Relay):
    def __init__(self, scenario):
        check(scenario in ("pair","decline","offline"), "invalid note path")
        super().__init__(scenario)
        self.first = None
        self.stream = bytearray()
        self.before = None

    def observe(self, seq, payload):
        if not payload:
            return
        if self.first is None:
            self.first = seq
        at = (seq-self.first) % (1<<32)
        check(at<=len(self.stream) and at+len(payload)<=4096, "note stream bound")
        same = min(len(payload),len(self.stream)-at)
        check(self.stream[at:at+same]==payload[:same], "inconsistent retransmission")
        self.stream.extend(payload[same:])
        check(b"Caf\xc3\xa9 " not in self.stream, "clear document")

    def route(self, index, frame):
        repeat = super().route(index,frame)
        check(repeat==1 and b"Caf\xc3\xa9 " not in frame, "unexpected forward datagram")
        if index==0 and word(frame,12)==0x800 and frame[23]==6:
            # Envelope, checksum and lengths were checked before forwarding.
            tcp = frame[34:14+word(frame,16)]
            self.observe(int.from_bytes(tcp[4:8],"big"),tcp[4*(tcp[12]>>4):])
        return repeat

    def lengths(self):
        pos = 0
        sizes = []
        while pos<len(self.stream):
            check(5<=len(self.stream)-pos and len(sizes)<8, "record framing")
            check(self.stream[pos:pos+3]==bytes((23 if sizes else 22,3,3)), "outer TLS header")
            size = 5+word(self.stream,pos+3)
            check(size>=6 and pos+size<=len(self.stream), "incomplete test record")
            sizes.append(size)
            pos += size
        return sizes

    def decide(self, reply):
        super().decide(reply)
        # ClientHello, encrypted Finished and the fixed 44-byte offer.
        # The transfer request and body must not be on this side of the gate.
        sizes = self.lengths()
        check(self.before is None and len(sizes)==3 and 100<=sizes[0]<=517
              and sizes[1:]==[58,66], "early transfer")
        self.before = sizes

    def report(self):
        after = self.lengths()
        if self.scenario=="offline":
            check(not after and self.before is None, "offline transfer")
        else:
            # Header, key update and 14-byte note are absent on decline.
            suffix = [194,27,36,24] if self.scenario=="pair" else [24]
            check(self.before is not None and after==self.before+suffix, "transfer schedule")
        return dict(super().report(), before=self.before, after=after)


def unpack_forward(arch, sizes, expected, data):
    check(arch in ("arm64","x86_64") and type(sizes) is tuple and len(sizes)==3 and
          all(type(n) is int and 1024<=n<=16777216 for n in sizes)
          and sum(sizes)==len(data)<=20971520, "three bounded artifacts")
    other = "x86_64" if arch=="arm64" else "arm64"
    blobs = []
    pos = 0
    for isa,n,stamp in zip((arch,other,arch),sizes,expected,strict=True):
        raw=data[pos:pos+n]
        pos+=n
        # Only the unused trailing zero padding of the 16 MiB test ESP
        # is elided. Check the digest of every full image before use.
        if isa=="x86_64":
            check(raw[-1]!=0, "noncanonical padding")
            raw=raw.ljust(16777216,b"\0")
        artifact(isa,raw,stamp)
        blobs.append(raw)
    check(blobs[0]!=blobs[2],"removable service")
    return [arch,other],blobs


def forward(arch, sizes, expected, challenges, volumes, mode):
    resource.setrlimit(resource.RLIMIT_AS,(1280*1024**2,)*2)
    check(mode in ("forward","refuse","withdraw"), "forwarding profile")
    check(len(challenges)==len(set(challenges))==4 and
          all(re.fullmatch("[0-9a-f]{8}",t) for t in challenges), "forward challenges")
    check(len(volumes)==len(set(volumes))==2 and
          all(re.fullmatch("[0-9a-f]{32}",v) for v in volumes), "forward volumes")
    isas,blobs = unpack_forward(arch,sizes,expected,sys.stdin.buffer.read(20971521))
    with Path("/tmp/input.bin").open("xb") as f:
        f.write(blobs[2])
    with Path("/tmp/data.bin").open("xb") as f:
        f.truncate(8388608)
    source,tokens = challenges[0],challenges[1:]
    writer=boot(arch,"send_x64" if arch=="arm64" else "send_arm64",
                source.encode(),1,volumes[0].encode(),True)
    check(writer["complete"] and writer["status"]==0 and len(writer["frames"])==5,
          "offline document writer")
    scenario={"forward":"pair","refuse":"decline","withdraw":"offline"}[mode]
    results=paired_guests(isas,blobs[:2],tokens,volumes,scenario,ForwardRelay(scenario),writer["disk"])
    check(len(results)==3 and results[0]["disk"]==writer["disk"], "native source changed")
    for i,result in enumerate(results,2):
        result["episode"]=i
    print(json.dumps([writer,*results]))
