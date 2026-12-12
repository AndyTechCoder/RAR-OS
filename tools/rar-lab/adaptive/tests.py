"""Pure lab boundary checks. No Docker, compiler, emulator or guest."""
import json
from pathlib import Path
import unittest

HERE = Path(__file__).parent
scope = {"__name__": "data_only"}
for name in ("guard", "build", "launch", "app_frames", "routes", "postcards", "sends", "look", "packing", "seat", "device_apps", "pair", "forward", "removal", "controller", "verify"):
    path = HERE / (name + ".py")
    exec(compile(path.read_text(), str(path), "exec"), scope)


class Lab(unittest.TestCase):
    def test_refused_offer_binds_challenge_and_independently_expected_document(self):
        refusal=scope["refused_check"]
        note="Café 01234567".encode()
        wanted="RAR-LINK:REFUSED=97fc0593c81578d253c3bc5a09b3c6b564905855c4a5e1f869285c88de8213cb"
        self.assertEqual(refusal(note,"89abcdef"),wanted)
        for altered in (note[:-1],note+b"x",note[::-1]):
            self.assertNotEqual(refusal(altered,"89abcdef"),wanted)
        self.assertNotEqual(refusal(note,"89abcdee"),wanted)
        for body,token in ((b"","89abcdef"),(b"a"*16385,"89abcdef"),(note,"89abcd"),(note,"ffffffff\n")):
            with self.assertRaises(ValueError):
                refusal(body,token)

    def test_batched_tls_rejection_stops_before_online(self):
        check=scope["validate_stages"]
        check("unpaired",1,[0,5])
        check("unpaired",1,[0,5,6])
        check("unpaired",0,list(range(7)))
        for role,stages in [(0,list(range(6))),(1,[0]),(1,[5]),(1,[0,5,5]),
                            (1,[0,5,7]),(1,[0,5,6,7]),(0,list(range(8)))]:
            with self.assertRaises(ValueError):
                check("unpaired",role,stages)
        for stages in ([0,5,7,9],[0,5,6,7],[0,6,7,9],[0,5,6,7,8,9,9]):
            with self.assertRaises(ValueError):
                check("pair",1,stages)

    def test_full_session_proof_is_bound_to_the_challenge_tree_and_screen_order(self):
        r = {"source": "9"*40, "nonce": "1234fefe"}
        views = [bytes([i])*40 for i in range(6)]
        tree = "a"*64
        raw = ("SOURCE " + r["source"] + "\nNATIVE " + r["nonce"] + "\n" +
               "".join(f"RASTER {i} {scope['sha'](v)}\n" for i,v in
                       zip((3,5,14,35,36,38), views, strict=True)) + f"TREE {tree}\n").encode()
        check = scope["session_reference"]
        check(r,views,tree,raw)
        for changed in [views[:-1],views[::-1],[*views[:-1],views[0]]]:
            with self.assertRaises(ValueError):
                check(r,changed,tree,raw)
        for corrupt in [raw[1:],raw+b"\n",raw+b"x"*1024,raw.replace(b"1234fefe",b"76543210"),
                        raw.replace(b"9999",b"aaaa"),raw.replace(b"TREE a",b"TREE b")]:
            with self.assertRaises(ValueError):
                check(r,views,tree,corrupt)

    def test_all_boot_records_bind_their_number_disk_and_clock(self):
        check = scope["boot_identity"]
        good = dict(episode=1, complete=True, status=0, disk="a"*64, elapsed_ms=[0, 0, 40001])
        check(good, 1)
        for field, rejected in [
            ("episode", [False, True, 0, 2, 1.0]),
            ("complete", [False, 1]),
            ("status", [False, 0.0, 1, -1]),
            ("disk", [None, "x"*64, "a"*63, "b"*65, "A"*64, "a"*64+"\n"]),
            ("elapsed_ms", [None, [], [0]*601, [True], [0.5], [0, 40002], [-1, 3], [1, 0]])
        ]:
            for value in rejected:
                with self.assertRaises(ValueError):
                    check(dict(good, **{field:value}), 1)
            with self.assertRaises(ValueError):
                check({k:v for k,v in good.items() if k != field}, 1)

    def test_device_app_scripts_round_trip_and_bound_the_input_source(self):
        for kind in ("keys","type"):
            fixture = (HERE.parents[2]/"tests/compat"/(kind+".txt")).read_text()
            self.assertEqual(fixture,scope["typing_fixture"](kind))
            for token in [b"12345678",b"deadbeef"]:
                for boot in (1,2):
                    actions,names,pages,opened=scope["typing_frames"](kind,token,boot)
                    focused = False
                    active = raw = 0
                    for event in actions:
                        if type(event) is bytes:
                            self.assertEqual(focused,event[:1]==b"U")
                            self.assertIn(event[:1],(b"T",b"D",b"U",b"I",b"S"))
                            self.assertLessEqual(len(event),11)
                            focused=event[:1]==b"D"
                        else:
                            self.assertTrue(focused)
                            commands,send,label=event
                            self.assertIs(type(send),bool)
                            self.assertEqual(len(commands),1)
                            raw+=1
                            active+=int(send)
                            cmd=commands[0]
                            self.assertIn(cmd["type"],("key","btn","rel"))
                            if cmd["type"]=="rel":
                                self.assertIn(cmd["data"]["axis"],("x","y"))
                                self.assertTrue(1<=abs(cmd["data"]["value"])<=32)
                            if cmd["type"]=="btn":
                                self.assertEqual(cmd["data"]["button"],"left")
                            if cmd["type"]=="key":
                                self.assertEqual(cmd["data"]["key"]["type"],"qcode")
                    self.assertFalse(focused)
                    self.assertEqual(len(pages),len(actions)-raw+active-int(boot==1))
                    for cpu in ("x64","arm64"):
                        self.assertEqual(scope["CAPTURES"][kind+"_"+cpu][boot-1],len(names)+1)
                    revisions=[1] if boot==1 else [3,5]
                    launches=[dict(code=c,rights=r,revision=v)
                              for (c,r),v in zip(opened.values(),revisions,strict=True)]
                    check=scope["device_states"]
                    check(kind,boot,actions,names,pages,launches)
                    with self.assertRaises(ValueError):
                        check(kind,boot,actions,names,pages.swapcase(),launches)
                    launches[-1]["revision"]-=1
                    with self.assertRaises(ValueError):
                        check(kind,boot,actions,names,pages,launches)
        for args in [("unknown",b"01234567",1),("keys",b"0000000x",1),("type",b"deadbeef",True)]:
            with self.assertRaises(ValueError):
                scope["typing_frames"](*args)

    def test_device_app_metrics_do_not_accept_missed_cancellation_or_an_extra_write(self):
        check=scope["device_counts"]
        vals=[53,32,2,1,2,20,1,48,12,13,0,2,4]
        self.assertEqual(check("keys",1,vals,53,32)["ignored"],21)
        for i,value in enumerate([52,31,1,2,3,0,33,8192,0,11,3,5,3600]):
            with self.assertRaises(ValueError):
                check("keys",1,vals[:i]+[value]+vals[i+1:],53,32)
        for counts in [(54,32),(53,33)]:
            with self.assertRaises(ValueError):
                check("keys",1,vals,*counts)

    def test_reviewed_capture_limits_match_the_input_fixtures(self):
        limits=scope["CAPTURES"]
        self.assertEqual(set(limits),{"boot","workspace","persistence","session","pair","seat",
                                      "recovery","apps_arm64","apps_x64","removal","clients",
                                      "routes_arm64","routes_x64","cards_arm64","cards_x64","send_arm64","send_x64",
                                      "pack_arm64","pack_x64","look_arm64","look_x64",
                                      "keys_arm64","keys_x64","type_arm64","type_x64",
                                      "offline","decline","forward","refuse","withdraw",
                                      "silent","unpaired","lostreceipt","localtimeout","offertimeout"})
        for token in [b"12345678",b"deadbeef"]:
            frames=tuple(len(scope["app_frames"](token,n)[1])+1 for n in (1,2))
            self.assertEqual(frames,(17,9))
            for name in ("apps_arm64","apps_x64"):
                self.assertEqual(limits[name],frames)
            self.assertEqual(limits["session"],(len(scope["session_frames"](token)[1]),0))
        self.assertEqual(limits["pair"],(2,7,0))
        scripts=[scope["removal_frames"](b"feedc0de",i) for i in range(1,4)]
        self.assertEqual(limits["removal"],tuple(len(v)+(i!=1) for i,(_,v) in enumerate(scripts)))
        fixture=[]
        for i,(inputs,views) in enumerate(scripts):
            self.assertTrue(all(2<=len(e)<=11 for e in inputs))
            self.assertEqual(inputs[-1][0],ord("S"))
            self.assertTrue(all(0<=step<len(inputs) for step in views))
            for n,data in enumerate(inputs):
                fixture.append(data.hex()+" "+views.get(n,"-"))
        reference=(HERE.parents[2]/"tests/compat/removal.hex").read_text().splitlines()
        self.assertEqual(reference,fixture)
        for token,phase in [(b"too long here",1),(b"DEADBEEF",2),(b"feedc0de",4)]:
            with self.assertRaises(ValueError):
                scope["removal_frames"](token,phase)
        self.assertEqual(limits["workspace"],(3,))
        self.assertEqual(limits["boot"],(0,))
        self.assertEqual(limits["recovery"],(1,1))
        self.assertEqual(limits["persistence"],(0,0))

    def test_native_client_inputs_and_bounds(self):
        limits=scope["CAPTURES"]["clients"]
        self.assertEqual(limits,(8,11,5))
        fixture=[]
        wire=0
        for n,count in enumerate((22,30,8),start=1):
            packets,views=scope["removal_frames"](b"feedc0de",n,True)
            labels,widths,pages=scope["CLIENTS"][n]
            self.assertEqual(len(packets),count)
            self.assertEqual(len(views)+1,limits[n-1])
            self.assertEqual(list(views.values()),list(labels[:-1]))
            self.assertEqual(len(labels),len(widths))
            self.assertTrue(all(2<=len(e)<=11 for e in packets))
            self.assertTrue(all(0<=k<count for k in views))
            self.assertEqual(packets[-1][0],ord("S"))
            if n!=2:
                self.assertEqual(len(pages),count)
            for at,packet in enumerate(packets):
                fixture.append(packet.hex()+" "+views.get(at,"-"))
            wire+=sum(4*((w*480*3+32)//3+1) for w in widths)
            for token in (b"00000000",b"ffffffff",b"189abcde"):
                changed,captures=scope["removal_frames"](token,n,True)
                self.assertEqual(views,captures)
                self.assertEqual(len(changed),count)
                if n==2:
                    self.assertEqual(changed[14],b"K\x02\x05"+str(10000+int(token,16)%90000).encode())
                    changed[14]=packets[14]
                self.assertEqual(packets,changed)
        self.assertEqual(fixture,(HERE.parents[2]/"tests/compat/clients.hex").read_text().splitlines())
        self.assertLess(wire+1024*1024,20*1024*1024)

    def test_route_challenges_and_bounded_capture_list(self):
        self.assertEqual(scope["route_fixture"](),
                         (HERE.parents[2] / "tests/compat/routes.hex").read_text())
        make=scope["route_frames"]
        budget=0
        for episode,(count,seen) in enumerate(((63,12),(53,10)),1):
            events, names, pages, opens = make(b"feedc0de",episode)
            other, labels, states, order = make(b"aabb2398",episode)
            self.assertEqual((labels,states,order),(names,pages,opens))
            self.assertEqual((len(events),len(names)+1,len(opens)), (count,seen,6))
            for mode in ("routes_arm64","routes_x64"):
                self.assertEqual(scope["CAPTURES"][mode][episode-1],seen)
            self.assertEqual((pages[0],pages[-1]),(".","."))
            self.assertEqual(events[-1],b"S"+bytes([len(pages)]))
            self.assertEqual(pages.count("!"),0 if episode==1 else 2)
            self.assertEqual(len(set(names.values())),len(names))
            self.assertTrue(all(label.isalpha() and label.islower() for label in names.values()))
            self.assertTrue(all(pages[i]==v[0] and v[1]&1 for i,v in opens.items()))
            width=320
            accepted=0
            changed=0
            for i,(a,b) in enumerate(zip(events,other,strict=True)):
                if i in names:
                    budget+=4*width*480+32
                self.assertTrue(2<=len(a)<=11 and a[:1] in (b"B",b"T",b"S",b"K",b"I",b"C",b"D",b"U"))
                if b!=a:
                    changed+=1
                    self.assertTrue(a[:1] in (b"I",b"K") and len(a)==11 and a[2]==8)
                    self.assertEqual(b,a[:3]+b"aabb2398")
                if a[1]==accepted:
                    self.assertTrue(i>0 and a==events[i-1] and a[:1]==b"T")
                    continue
                accepted+=1
                self.assertEqual(a[1],accepted)
                if a[:1] in (b"D",b"U"):
                    width=640 if a[:1]==b"D" else 320
            self.assertEqual(width,320)
            self.assertEqual((accepted,changed),(len(pages),5-episode))
            budget+=4*width*480+32
        self.assertLess(budget,19*1024*1024)
        for token, episode in [(b"00",1),("deadbeef",2),(b"1234\0def",1),(b"12345678",0),(b"12345678",3)]:
            with self.assertRaises(ValueError):
                make(token,episode)

    def test_checklist_challenge_epoch_document_and_floor(self):
        self.assertEqual(scope["pack_fixture"](),
                         (HERE.parents[2] / "tests/compat/packtrace.hex").read_text())
        make = scope["pack_frames"]
        for token,n in [(b"1234",1), ("abcdef01",1), (b"1234567g",2), (b"abcd0123",True),
                        (b"abcd0123",3), (b"DEADBEEF",0), (bytearray(b"12345678"),1)]:
            with self.assertRaises(ValueError):
                make(token,n)
        for n,total,count,revs in [(1,37,13,[1,1,4,5]),(2,34,9,[5,5,7,8])]:
            events,names,pages,opens = make(b"feedc0de",n)
            other = make(b"badc1a55",n)
            self.assertEqual((names,pages,opens),other[1:])
            self.assertEqual(len(events),total)
            self.assertEqual(len(names)+1,count)
            for mode in ("pack_arm64","pack_x64"):
                self.assertEqual(scope["CAPTURES"][mode][n-1],count)
            launch = [dict(step=i,code=mark,rights=rights,revision=rev)
                      for (i,(mark,rights)),rev in zip(opens.items(),revs,strict=True)]
            scope["pack_states"](n,pages,launch)
            for attack in [pages.replace("o","O",1),pages.replace("?","."),pages[:-1]]:
                with self.assertRaisesRegex(ValueError, "checklist decision"):
                    scope["pack_states"](n,attack,launch)
            for field,value in [("step",0),("code","L"),("rights",3),("revision",1)]:
                with self.assertRaisesRegex(ValueError, "checklist launch"):
                    scope["pack_states"](n,pages,[{**row,field:value} for row in launch])
            mark = stale = challenges = 0
            for event,changed in zip(events,other[0],strict=True):
                self.assertTrue(2 <= len(event) <= 11 and event[0] in b"BTIKCSZDU")
                if changed != event:
                    challenges += 1
                    self.assertEqual(event[:3],changed[:3])
                    self.assertEqual((event[0],event[2]),(ord("I" if n==1 else "K"),8))
                    self.assertEqual((event[3:],changed[3:]),(b"feedc0de",b"badc1a55"))
                if event[1] == mark:
                    stale += 1
                    self.assertEqual((n,mark,event),(1,8,events[7]))
                else:
                    mark += 1
                    self.assertEqual(mark,event[1])
            self.assertEqual((stale,challenges),(int(n==1),1))
            self.assertEqual(events[-1],bytes([83,mark]))

    def test_location_uses_fixed_input_and_a_separate_confirmation(self):
        self.assertEqual(scope["look_fixture"](),
                         (HERE.parents[2] / "tests/compat/look.hex").read_text())
        make = scope["look_frames"]
        for token,n in [(b"1234",1), ("abcdef01",1), (b"1234567g",2), (b"abcd0123",True),
                        (b"abcd0123",3), (b"DEADBEEF",0), (bytearray(b"12345678"),1)]:
            with self.assertRaises(ValueError):
                make(token,n)
        for n,total,count in [(1,40,13),(2,20,9)]:
            result = make(b"feedc0de",n)
            self.assertEqual(result,make(b"badc1a55",n))
            events,names,pages,opens = result
            self.assertEqual((len(events),len(names)+1),(total,count))
            for mode in ("look_arm64","look_x64"):
                self.assertEqual(scope["CAPTURES"][mode][n-1],count)
            launch = [dict(step=i,code=mark,rights=rights) for i,(mark,rights) in opens.items()]
            scope["look_states"](n,pages,launch)
            for attack in [pages.replace("@","A",1),pages.replace("a","A"),pages[:-1]]:
                with self.assertRaisesRegex(ValueError, "location decision"):
                    scope["look_states"](n,attack,launch)
            with self.assertRaisesRegex(ValueError, "location launch"):
                scope["look_states"](n,pages,[dict(row,rights=9) for row in launch])
            mark = stale = 0
            for event in events:
                self.assertTrue(2 <= len(event) <= 8 and event[0] in b"BTPCSZDU")
                if event[1] == mark:
                    stale += 1
                    self.assertEqual((n,mark,event[2:]),(1,10,bytes([224,0,138,1])))
                else:
                    mark += 1
                    self.assertEqual(mark,event[1])
            self.assertEqual(stale,int(n==1))
            self.assertEqual(events[-1],bytes([83,mark]))

    def test_send_requires_separate_consent_and_an_independent_note(self):
        self.assertEqual(scope["send_fixture"](),
                         (HERE.parents[2] / "tests/compat/sends.hex").read_text())
        make = scope["send_frames"]
        for token,episode in [(b"fff",1),(b"FFFFFFFF",1),("12345678",1),(b"12345678",True),
                              (b"1234 567",2),(b"12345678",0),(b"12345678",3)]:
            with self.assertRaises(ValueError):
                make(token,episode)
        for n,total,count in [(1,32,13),(2,23,9)]:
            events,names,pages,opens = make(b"feedc0de",n)
            other,labels,views,grant = make(b"badc1a55",n)
            self.assertEqual((len(events),len(names)+1),(total,count))
            self.assertEqual((names,pages,opens),(labels,views,grant))
            for mode in ("send_arm64","send_x64"):
                self.assertEqual(scope["CAPTURES"][mode][n-1],count)
            launch = [dict(step=i,code=mark,rights=rights) for i,(mark,rights) in opens.items()]
            scope["send_states"](n,pages,launch)
            for attack in [pages.replace("]","["),pages.replace("+","]"),pages[:-1]]:
                with self.assertRaisesRegex(ValueError, "handoff decision"):
                    scope["send_states"](n,attack,launch)
            with self.assertRaisesRegex(ValueError, "handoff launch"):
                scope["send_states"](n,pages,[dict(row,rights=15) for row in launch])
            previous = None
            changed = stale = stamp = 0
            for a,b in zip(events,other,strict=True):
                self.assertTrue(2 <= len(a) <= 11 and a[0] in b"BTPCSIZKDU")
                if a != b:
                    self.assertIn(a[0],b"IK")
                    self.assertEqual((a[2:],b[2:]),(b"\x08feedc0de",b"\x08badc1a55"))
                    changed += 1
                if a[1] == stamp:
                    self.assertEqual(a,previous)
                    self.assertEqual(pages[stamp],"]")
                    stale += 1
                else:
                    stamp += 1
                    self.assertEqual(a[1],stamp)
                previous = a
            self.assertEqual((changed,stale,stamp),(1,int(n==1),len(pages)))

    def test_postcard_challenges_and_extended_generation(self):
        self.assertEqual(scope["postcard_fixture"](),
                         (HERE.parents[2] / "tests/compat/postcards.hex").read_text())
        make=scope["postcard_frames"]
        budget=0
        for n,total,images,count in [(1,529,14,3),(2,34,8,4)]:
            events, pics, pages, opens=make(b"feedc0de",n)
            other, labels, view, stamps=make(b"badc1a55",n)
            self.assertEqual((pics,pages,opens),(labels,view,stamps))
            self.assertEqual((len(events),len(pics)+1,len(opens)),(total,images,count))
            self.assertTrue(all(pages[i]==v[0] and v[1]&1 for i,v in opens.items()))
            self.assertEqual(len(set(pics.values())),images-1)
            self.assertTrue(all(0<=i<total and label.islower() and label.isalpha()
                                for i,label in pics.items()))
            for mode in ("cards_arm64","cards_x64"):
                self.assertEqual(scope["CAPTURES"][mode][n-1],images)
            width, stamp, changed=320,0,0
            repeated={}
            for i,(a,b) in enumerate(zip(events,other,strict=True)):
                if i in pics:
                    budget+=4*width*480+32
                op=a[0]&127
                size=5 if a[0]&128 else 2
                self.assertTrue(size<=len(a)<=14 and op in b"BTGCSDKIU")
                generation=int.from_bytes(a[1:size],"little")
                self.assertEqual(generation>255,size==5)
                self.assertGreater(generation,0)
                if a!=b:
                    changed+=1
                    self.assertIn(op,b"IK")
                    self.assertEqual(a[size:],b"\x08feedc0de")
                    self.assertEqual(b,a[:size]+b"\x08badc1a55")
                if generation<=stamp:
                    repeated[i]=generation
                    continue
                stamp+=1
                self.assertEqual(generation,stamp)
                if op in b"DU":
                    width=640 if op==ord("D") else 320
            self.assertEqual((stamp,changed,width),(len(pages),4-n,320))
            self.assertEqual(repeated,{256:1,513:257,514:1} if n==1 else {})
            self.assertEqual(events[-1][0]&127,ord("S"))
            if n==1:
                self.assertEqual(events[257],b"\xcb\x01\x01\0\0\x08feedc0de")
                self.assertEqual(events[513],b"\xc2\x01\x01\0\0A\x01\x19\x01")
            budget+=4*320*480+32
        self.assertLess(budget,19*1024*1024)
        for token, episode in [(b"123",1),("deadbeef",2),(b"12345678",False),(b"deadbeef",3),
                               (b"DEADBEEF",1),(b"1234\0def",2),(b"deadbeef",1.0)]:
            with self.assertRaises(ValueError):
                make(token,episode)

    def test_postcard_discard_requires_consent_after_display_loss(self):
        validate=scope["postcard_states"]
        for n in (1,2):
            _,_,pages,opens=scope["postcard_frames"](b"deadbeef",n)
            launches=[dict(step=i,code=mark,rights=r) for i,(mark,r) in opens.items()]
            validate(n,pages,launches)
            for i,page in enumerate(pages):
                changed=pages[:i]+("." if page=="!" else "!")+pages[i+1:]
                with self.assertRaisesRegex(ValueError, "discard decisions"):
                    validate(n,changed,launches)
            for i,row in enumerate(launches):
                bad=dict(row,rights=1 if row["rights"]==3 else 3)
                with self.assertRaisesRegex(ValueError, "incorrect postcard"):
                    validate(n,pages,launches[:i]+[bad]+launches[i+1:])

    def test_application_frames(self):
        path = HERE.parents[2] / "tests/compat/session.hex"
        self.assertEqual(scope["frame_fixture"](), path.read_text())
        budget = 0
        for n, expected in enumerate(((93, 16), (71, 8)), 1):
            indices = {}
            events, names, pages, opens = scope["app_frames"](b"deadbeef", n, placeholders=indices)
            self.assertEqual((len(events),len(names)),expected)
            self.assertEqual(pages[0],".")
            self.assertEqual(pages[-1],".")
            self.assertEqual(events[-1],b"S"+bytes([len(pages)]))
            self.assertEqual(len(opens),8)
            self.assertEqual(list(opens.values())[-1], ("T" if n == 1 else "t", 3))
            self.assertTrue(pages.endswith("%.??tt&&.%%..") if n == 2 else
                            pages.endswith("%.?TT&T&.%."))
            self.assertEqual(pages.count("&"),2)
            self.assertTrue(all(pages[i]==v[0] and v[1]&1 for i,v in opens.items()))
            self.assertTrue(all(2<=len(packet)<=11 for packet in events))
            self.assertEqual(sum(e.endswith(b"deadbeef") for e in events),int(n==1))
            self.assertFalse(any(e[:1]==b"I" for e in events))
            self.assertEqual(list(indices.values()),list(range(8))*(2 if n==1 else 1))
            self.assertTrue(all(events[i][:1]==b"T" for i in indices))
            second = scope["app_frames"](b"10987653", n)[0]
            self.assertEqual({i for i,packet in enumerate(events) if packet!=second[i]},
                             set(indices)|{i for i,e in enumerate(events) if e[:1]==b"K"})
            self.assertTrue(all(name.isalpha() for name in names.values()))
            width = 320
            for i,e in enumerate(events):
                if i in names:
                    budget += 4*width*480 + 32
                if e[:1] in (b"D",b"U"):
                    width = 640 if e[:1]==b"D" else 320
            self.assertEqual(width,320)
            budget += 4*width*480 + 32
        self.assertLess(budget,19*1024*1024)
        for nonce, n in [(b"abc",1),(b"ABCD0000",2),(b"deadbeef",3),(b"dead\xffeef",1),("deadbeef",1)]:
            with self.assertRaises(ValueError):
                scope["app_frames"](nonce,n)

    def test_elf_reservations(self):
        import struct
        raw = bytearray(3*4096+120)
        raw[:7] = b"\x7fELF\x02\x01\x01"
        struct.pack_into("<HHIQQ",raw,16,2,183,1,0x400000,64)
        struct.pack_into("<HHH",raw,52,64,56,3)
        for i,flags in enumerate([5,4,6]):
            base = 0x400000 + i*4096
            struct.pack_into("<II6Q", raw, 64+56*i, 1,flags,(i+1)*4096,base,base,120,120,4096)
        usage = scope["image_usage"]
        self.assertEqual(usage(raw,"arm64")["mapped"],3*4096)
        for at, value in [(18,62),(24,1),(32,128),(56,4),(68,7),(73,0xab),
                          (83,0x50),(96,0),(104,126),(113,8),(218,0x21)]:
            bad=bytearray(raw)
            bad[at]=value
            with self.assertRaises(ValueError,msg=(at,value)):
                usage(bad,"arm64")
        with self.assertRaises(ValueError):
            usage(raw[:200],"arm64")
        with self.assertRaises(ValueError):
            usage(raw,"x86_64")

    def test_session(self):
        frames, capture = scope["session_frames"](b"feedc0de")
        self.assertEqual(len(frames),39)
        self.assertEqual(sorted(capture),[3,5,14,35,36,38])
        payloads = (HERE.parents[2] / "tests/adaptive/session.hex").read_text().splitlines()
        self.assertEqual([frame.hex() for frame in frames], payloads)

    def test_disposable_device_inventory_excludes_extra_arguments(self):
        validate=scope["board_inventory"]
        for arch in ("arm64","x86_64"):
            args=scope["profile"](arch)
            validate(arch,args,False)
            if arch=="arm64":
                with self.assertRaises(ValueError):
                    validate(arch,args,True)
                args=args+["-device","virtio-keyboard-device","-device","virtio-mouse-device"]
                with self.assertRaises(ValueError):
                    validate(arch,args,False)
            validate(arch,args,True)
            for changed in (args[:-1],args+["extra"],args+[None],args[::-1]):
                with self.assertRaises(ValueError):
                    validate(arch,changed,True)
            for i in (0,1):
                peer=scope["pair_args"](arch,i,13)
                validate(arch,peer,False,i)
                with self.assertRaises(ValueError):
                    validate(arch,peer,False,1-i)
                with self.assertRaises(ValueError):
                    validate(arch,peer,True,i)
                with self.assertRaises(ValueError):
                    validate(arch,scope["profile"](arch)+peer[-5:],False,i)

    def test_keyboard_actions_are_closed_and_match_the_physical_replay(self):
        frames=scope["seat_frames"]
        commands,names,fixture=frames(b"feedc0de")
        self.assertEqual(fixture,(HERE.parents[2]/"tests/adaptive/seat.txt").read_text())
        self.assertEqual(scope["CAPTURES"]["seat"],(11,1))
        self.assertEqual(list(names),[0,34,38,42,59,63,67,72])
        self.assertEqual(len(commands),72)
        self.assertEqual([len(seq) for seq in commands[4:10]],[6,0,0,0,0,0])
        self.assertEqual(max(len(seq) for seq in commands),6)
        self.assertEqual(len([seq for seq in commands if seq]),67)
        self.assertEqual(sum(map(len,commands)),72)
        self.assertEqual(commands[-1],[{"type":"btn","data":{"button":"left","down":True}}])
        pos={"x":320,"y":240}
        body=[]
        for seq in commands:
            for event in seq:
                kind,data=event["type"],event["data"]
                self.assertIn(kind,("key","rel","btn"))
                if kind=="rel":
                    self.assertIn(data["axis"],pos)
                    self.assertTrue(1<=abs(data["value"])<=32)
                    pos[data["axis"]]+=data["value"]
                if kind=="key":
                    self.assertEqual(data["key"]["type"],"qcode")
                    if data["down"]:
                        body.append(data["key"]["data"])
                if kind=="btn":
                    self.assertEqual(data["button"],"left")
        self.assertEqual(pos,{"x":584,"y":64})
        self.assertEqual(body[9:17],list("b9840b9e"))
        for value in (b"00000000",b"ffffffff",b"92aa6400"):
            changed,snapshots,_=frames(value)
            self.assertEqual(names,snapshots)
            self.assertEqual(changed[:18]+changed[34:],commands[:18]+commands[34:])
            self.assertNotEqual(changed[18:34],commands[18:34])
        for value in (b"",0,[],b"feedc0de\n",b"FEEDC0DE","feedc0de",b"1234567.",b"123456789"):
            with self.assertRaises(ValueError):
                frames(value)

    def test_seat_requires_every_observation_and_exact_fresh_disk(self):
        import base64
        run=dict(source="1"*40,nonce="abcde123")
        tree="f"*64
        def ppm(w):
            return f"P6\n{w} 480\n255\n".encode()+bytes(range(256))*(w*480*3//256)
        a,b=ppm(320),ppm(640)
        images=[a]+[b]*8+[a,a,a]
        hashes=[scope["sha"](v) for v in images]
        rows=[f"RASTER {i} {h}" for i,h in enumerate(hashes)]
        rows.insert(11,"SNAPSHOT "+tree)
        raw=("\n".join(["SOURCE "+run["source"],"DESKTOP "+run["nonce"],*rows,"PAINTED 41"])+"\n").encode()
        read=scope["seat_reference"]
        self.assertEqual(read(run,raw),(hashes,tree))
        for bad in (raw[:-1],raw+b"x",raw.replace(b"41\n",b"40\n"),
                    raw.replace(b"RASTER 4 ",b"RASTER 5 "),raw.replace(b"abcde123",b"12345678")):
            with self.assertRaises(ValueError):
                read(run,bad)
        frames=[base64.b64encode(i).decode() for i in images]
        boot=dict(frames=frames[:-1],disk="9"*64,elapsed_ms=[0]*82+[750,760])
        metrics="RAR-SEAT:TIMES=72,41,1,6,68,12,12,0,1,4"
        proof="RAR-WORK:SNAPSHOT="+tree
        start=["RAR-APP:IPC-OK"]+[f"RAR-LAB:VOLUME-{i}" for i in range(4)]
        trace=(start+["RAR-LAB:TOUCH","RAR-LAB:COMPOSE","RAR-LAB:COMPACT"]+
               ["RAR-LAB:INPUT"]*72+[metrics,"RAR-LAB:UNDOCK","RAR-SEAT:RETIRED",
                    "RAR-LAB:RESUME",proof,"RAR-LAB:STORED","RAR-LAB:COMPLETE"])
        check=scope["seat_evidence"]
        summary=check(boot,trace,[],(hashes,tree))
        self.assertEqual(summary["maximum_ticks"],4)
        for wrong in (trace[:-1],trace[:9]+trace[10:],trace[:-5]+trace[-4:],
                      [s.replace("41,1,6","41,1,33") for s in trace],
                      [s.replace("0,1,4","0,5,4") for s in trace]):
            with self.assertRaises(ValueError):
                check(boot,wrong,[],(hashes,tree))
        with self.assertRaises(ValueError):
            check(dict(boot,frames=frames[1:]),trace,[],(hashes,tree))
        second=dict(boot,frames=frames[-1:],elapsed_ms=[0]*7)
        end=start+[proof,"RAR-LAB:REOPEN","RAR-LAB:COMPLETE"]
        self.assertTrue(check(second,end,[boot],(hashes,tree))["read_only"])
        with self.assertRaises(ValueError):
            check(dict(second,disk="0"*64),end,[boot],(hashes,tree))
        with self.assertRaises(ValueError):
            check(second,end,[boot],(hashes,"b"*64))

    def test_profiles(self):
        for arch in ("arm64", "x86_64"):
            args = scope["profile"](arch)
            self.assertEqual(args[args.index("-nic") + 1], "none")
            self.assertEqual(args[args.index("-accel") + 1], "tcg,tb-size=32")
            self.assertEqual(args[args.index("-sandbox") + 1],
                             "on,obsolete=deny,elevateprivileges=deny,spawn=deny,resourcecontrol=deny")
            if arch == "x86_64":
                self.assertIn("if=ide,format=raw,file=/tmp/boot.bin,media=disk",args)
                self.assertNotIn("/tmp/input.bin"," ".join(args))
            for bad in ("snapshot=on", "/dev/", "-netdev", "-virtfs", "hostfwd", "kvm", "usb-host", "tcp:", "udp:"):
                self.assertNotIn(bad, " ".join(args))
        for bad in ("amd64", "arm", "x86_64 -device", "", "../"):
            with self.assertRaises(ValueError):
                scope["profile"](bad)

    def test_closed_pair(self):
        for arch in ("arm64","x86_64"):
            for index in (0,1):
                cmd = scope["pair_args"](arch,index,12)
                self.assertEqual(cmd.count("-netdev"),1)
                self.assertEqual(cmd[cmd.index("-netdev")+1],"socket,id=rar-net,fd=12")
                self.assertEqual(cmd[cmd.index("-nic")+1],"none")
                self.assertIn("-S",cmd)
                self.assertTrue(all(f"/tmp/peer{index}/" in a for a in cmd if "/tmp/" in a))
                for bad in ("tap","user,id","bridge,","udp:","tcp:","hostfwd","/dev/","-virtfs"):
                    self.assertNotIn(bad, " ".join(cmd))
                model = "virtio-net-device" if arch == "arm64" else "ne2k_isa"
                mac = scope["MACS"][index]
                props = dict(mac=mac,netdev="rar-net",realized=True,bootindex=-1)
                if arch=="x86_64":
                    props.update(iobase=768,irq=5)
                text = (f"rar-nic: index=0,type=nic,model={model},macaddr={mac}\n"
                        " \\ rar-net: index=0,type=socket,socket: fd=12 unix\n")
                status = dict(running=False,status="prelaunch")
                scope["inventory"](arch,index,12,text,status,props)
                for bad in (text + "tap\n",text.replace("fd=12","fd=4"),text.replace("socket","bridge")):
                    with self.assertRaises(ValueError):
                        scope["inventory"](arch,index,12,bad,status,props)
                for values in (dict(props,netdev="other"),dict(props,bootindex=0),dict(props,realized=False)):
                    with self.assertRaises(ValueError):
                        scope["inventory"](arch,index,12,text,status,values)
                with self.assertRaises(ValueError):
                    scope["inventory"](arch,index,12,text,dict(status,running=True),props)
        for i,fd in ((0,1),(0,-1),(0,4096),(1,"4"),(2,12),(True,12)):
            with self.assertRaises(ValueError):
                scope["pair_args"]("arm64",i,fd)

    def test_relay(self):
        def checksum(b):
            v = sum(int.from_bytes(b[i:i+2],"big") for i in range(0,len(b),2))
            while v>65535:
                v = (v&65535)+(v>>16)
            return (65535-v).to_bytes(2,"big")
        def segment(seq):
            eth = bytes.fromhex("0252415207020252415207010800")
            ip = bytes.fromhex("45000428000040004006") + bytes(2) + bytes.fromhex("c0000215c0000216")
            ip = ip[:10]+checksum(ip)+ip[12:]
            body = bytes.fromhex("c74424e3") + seq.to_bytes(4,"big") + bytes.fromhex("000000035018200000000000") + bytes(1024)
            tag = checksum(ip[12:]+bytes.fromhex("00060414")+body)
            return eth + ip + body[:16]+tag+body[18:]
        wire = scope["Relay"]()
        with self.assertRaises(ValueError):
            wire.route(0,segment(100))
        wire.authorize()
        with self.assertRaises(ValueError):
            wire.authorize()
        with self.assertRaises(ValueError):
            wire.fence(0)
        with self.assertRaises(ValueError):
            scope["Relay"]("offline").authorize()
        for mode in ("decline","unpaired"):
            other=scope["Relay"](mode)
            other.authorize()
            with self.assertRaises(ValueError):
                other.route(0,segment(100))
            with self.assertRaises(ValueError):
                other.fence(1)
        quiet=scope["Relay"]("silent")
        quiet.authorize()
        self.assertEqual(quiet.route(0,segment(100)),0)
        self.assertEqual(quiet.report()["withheld"],[1,0])
        lost=scope["Relay"]("lostreceipt")
        lost.authorize()
        lost.fence(1)
        with self.assertRaises(ValueError):
            lost.fence(1)
        self.assertTrue(lost.report()["fence"])
        a,b = segment(100),segment(1124)
        self.assertEqual(scope["classify"](0,a)[1], (100,1024,scope["sha"](bytes(1024))))
        syn = bytearray(a[:58])
        syn[16:18] = (44).to_bytes(2,"big")
        syn[24:26] = bytes(2)
        syn[24:26] = checksum(syn[14:34])
        syn[46:48] = bytes.fromhex("6002")
        syn[50:52] = bytes(2)
        syn[54:58] = bytes.fromhex("02040400")
        syn[50:52] = checksum(syn[26:34]+bytes.fromhex("00060018")+syn[34:])
        self.assertEqual(scope["classify"](0,bytes(syn)+bytes(2))[1],(100,0,scope["sha"](b"")))
        for bad in (a[:30],a[1:],bytes(1515),a[:-1]+b"x",a[:800]+b"RARDROP0"+a[808:],
                    a[:34]+bytes(22)+a[56:],a[:15]+bytes(11)+a[26:]):
            with self.assertRaises(ValueError):
                wire.route(0,bad)
        self.assertEqual([wire.route(0,p) for p in (a,b,a)], [0,2,1])
        self.assertEqual(wire.report()["recovered"],1)
        self.assertEqual(wire.report()["frames"],[3,0])

    def test_late_traffic_even_after_guest_exit_is_an_error(self):
        class Sim:
            def __init__(self,data,blocked=False):
                self.data=data
                self.blocked=blocked
            def getblocking(self):
                return self.blocked
            def recv(self,n):
                if self.data is None:
                    raise BlockingIOError
                return self.data[:n]
        scope["check_quiet"]([Sim(None),Sim(None)])
        for sock in (Sim(b""),Sim(bytes(60)),Sim(bytes(2000)),Sim(None,True)):
            with self.assertRaises(ValueError):
                scope["check_quiet"]([Sim(None),sock])
        with self.assertRaises(ValueError):
            scope["Relay"]("localtimeout").authorize()

    def test_local_approval_results_and_exact_readback_reference(self):
        r=dict(nonce="aabbcc44",scenario="localtimeout",source="c"*40)
        header="SOURCE "+"c"*40+"\nRENDERER "+"1"*64+"\nJOB localtimeout aabbcc44\n"
        lines=["IMAGE 1 send 320 "+"2"*64,"IMAGE 1 outcome 320 "+"3"*64,
               "IMAGE 2 listen 320 "+"4"*64,"IMAGE 2 outcome 320 "+"3"*64]
        rows=header+"\n".join(lines)+"\n"
        verify=scope["paired_reference"]
        self.assertEqual([len(v) for v in verify(r,rows.encode(),"1"*64)],[2,2])
        for bad in (rows+"\n",rows[:-1],rows.replace("320","640"),rows.replace("aabbcc44","aabbcc43"),
                    rows.replace("2 listen","1 send"),rows.replace("2"*64,"3"*64),
                    rows.replace("1"*64,"f"*64),rows.replace("\n","\r\n"),rows+lines[0]+"\n"):
            with self.assertRaises(ValueError):
                verify(r,bad.encode(),"1"*64)
        relay=scope["Relay"]("localtimeout")
        base=relay.report()
        check=scope["link_summary"]
        check("localtimeout",base)
        for update in (dict(authorized=True),dict(authorized=0),dict(later=1),dict(fence=True),
                       dict(octets=[0,60]),dict(frames=[0,1]),dict(withheld=[True,0]),dict(sha256="0"*64)):
            with self.assertRaises(ValueError):
                check("localtimeout",{**base,**update})
        with self.assertRaises(ValueError):
            check("silent",base)
        # Both packet accounting and a nonempty final digest must be
        # present before a simulated receipt-loss result can be accepted.
        packets=[dict(arp=1,dhcp=2,dns=2,tcp=18,echo=1),dict(arp=1,dhcp=2,dns=2,tcp=16,echo=1)]
        trace=dict(base,authorized=True,sha256="a"*64,fence=True,packets=packets,frames=[24,22],
                   octets=[14600,2300],withheld=[0,3],lost=1,duplicate=1,recovered=1,later=4,large=12)
        check("lostreceipt",trace)
        for update in (dict(withheld=[0,1]),dict(fence=False),dict(recovered=0),dict(large=-1),
                       dict(frames=[24,21]),dict(octets=[11879,2300]),dict(octets=[40000,2300])):
            with self.assertRaises(ValueError):
                check("lostreceipt",{**trace,**update})
        for mode in ("offline","pair","decline","unpaired","silent","offertimeout"):
            with self.assertRaises(ValueError):
                check(mode,trace)
        for update in (dict(large=19),dict(large=3),dict(recovered=8),dict(large=15)):
            with self.assertRaises(ValueError):
                check("lostreceipt",{**trace,**update})
        blank=dict(arp=0,dhcp=0,dns=0,tcp=0,echo=0)
        quiet=dict(base,authorized=True,packets=[dict(blank,dhcp=2),blank],frames=[2,0],
                   octets=[600,0],withheld=[2,0])
        with self.assertRaises(ValueError):
            check("silent",quiet)
        check("silent",dict(quiet,sha256="a"*64,octets=[564,0]))
        for n in (120,563):
            with self.assertRaises(ValueError):
                check("silent",dict(quiet,sha256="a"*64,octets=[n,0]))
        for sizes in ([12611,2300],[14600,1763]):
            with self.assertRaises(ValueError):
                check("lostreceipt",dict(trace,octets=sizes))

    def test_forwarded_note_never_selects_commands_or_images(self):
        self.assertEqual(scope["FORWARDS"],{"forward":"pair","refuse":"decline","withdraw":"offline"})
        values=("12345678","1"*32,b"T"*32,b"S"*32)
        for case,scenario in scope["FORWARDS"].items():
            a,b=(scope["exchanges"](i,scenario,*values,True) for i in (0,1))
            self.assertEqual((5,sum(row[2] for row in a),sum(row[2] for row in b),0),
                             scope["CAPTURES"][case])
            self.assertEqual(a[0][1],b"12345678\nU")
            self.assertEqual(b[0][1],b"12345678\nH")
            self.assertEqual(a[5][0],b"RAR-LAB:CHOOSE")
            self.assertEqual(sum(row[0]==b"RAR-LAB:SEED" for row in a+b),
                             0 if case=="withdraw" else 32)
            self.assertEqual(sum(row[0]==b"RAR-LAB:FENCE" for row in a+b),int(case=="forward"))
            if case=="withdraw":
                self.assertEqual(a[5][1],bytes([84,1,12,0,70,0]))
                self.assertFalse(any(row[0]==b"RAR-LAB:LOCAL" for row in a))
            else:
                self.assertEqual(a[5][1],bytes([84,1,10,1,70,0]))
                self.assertEqual(a[6][1],bytes([84,1,230,0,137,1]))
                self.assertEqual(a[7][1],bytes([84,2,230,0,137,1]))
        for bad in ("lostreceipt","offertimeout","unknown"):
            with self.assertRaises(ValueError):
                scope["exchanges"](1,bad,*values,True)
        check=scope["unpack_forward"]
        a=b"\x7fELF\x02\x01\x01"+bytes(9)+b"\x02\x00\xb7\x00"+bytes(1004)
        b=b"\xeb\x3c\x90"+bytes(507)+b"\x55\xaa"+bytes(511)+b"x"
        c=a+b"writer"
        raw=b"".join([a,b,c])
        sizes=(len(a),len(b),len(c))
        hashes=tuple(scope["digest"](v) for v in (a,b.ljust(16777216,b"\0"),c))
        isas,blobs=check("arm64",sizes,hashes,raw)
        self.assertEqual(isas,["arm64","x86_64"])
        self.assertEqual([len(v) for v in blobs],[1024,16777216,1030])
        for lens,pins,data in [(sizes,hashes,raw+b"\0"),(sizes,hashes,raw[:-1]+b"!"),
                               (sizes,hashes[::-1],raw),((True,2047,len(c)),hashes,raw),
                               ((1024,1025,len(c)),hashes,a+b+b"\0"+c),
                               ((1024,1024,1024),hashes[:2]+hashes[:1],a+b+a)]:
            with self.assertRaises(ValueError):
                check("arm64",lens,pins,data)

    def test_forward_records_stop_at_the_decision(self):
        def record(n,t=23):
            return bytes([t,3,3])+(n-5).to_bytes(2,"big")+bytes(n-5)
        relay=scope["ForwardRelay"]
        lengths=scope["transfer_lengths"]
        start=record(203,22)+record(58)+record(66)
        reply=bytes([84,7,230,0,137,1])
        for mode,ending in [("pair",[194,27,36,24]),("decline",[24])]:
            sim=relay(mode)
            sim.authorize()
            seq=2**32-150
            sim.observe(seq,start[:220])
            sim.observe(seq,start[:220])
            sim.observe(70,start[220:])
            with self.assertRaises(ValueError):
                sim.observe(seq,b"\x01")
            decision=reply if mode=="pair" else bytes([84,7,84,0,137,1])
            sim.decide(decision)
            with self.assertRaises(ValueError):
                sim.decide(decision)
            sim.observe(len(start)-150,b"".join(record(n) for n in ending))
            info=dict(sim.report(),octets=[1500,1500])
            lengths(mode,info)
            for bad in (dict(info,before=info["after"]),dict(info,before=None),
                        dict(info,after=info["after"][:-1]),dict(info,after=info["after"]+[36])):
                with self.assertRaises(ValueError):
                    lengths(mode,bad)
        lengths("offline",relay("offline").report())
        for data in (start+record(36),start+b"\0",start[:-1],start[203:],start[1:],bytes(4097),b"Caf\xc3\xa9 "):
            sim=relay("pair")
            sim.authorize()
            with self.assertRaises(ValueError):
                sim.observe(0,data)
                sim.decide(reply)

    def test_only_fixed_local_decisions(self):
        cases={"pair","offline","decline","silent","unpaired","lostreceipt","localtimeout","offertimeout"}
        self.assertEqual(set(scope["PAIRED_CASES"]),cases)
        args=("12345678","1"*32,b"T"*32,b"S"*32)
        for mode in cases:
            counts=[]
            for i in (0,1):
                offline=mode in ("offline","localtimeout")
                steps=scope["exchanges"](i,mode,*args)
                names=[event for event,_,_,_ in steps]
                self.assertEqual(names[-1],b"RAR-LAB:COMPLETE")
                self.assertLessEqual(len(steps),40)
                self.assertEqual(names[5],b"RAR-LAB:LOCAL")
                self.assertEqual(names.count(b"RAR-LAB:LOCAL"),1)
                self.assertEqual(names.count(b"RAR-LAB:SEED"),0 if offline else 16)
                if not offline:
                    self.assertGreater(names.index(b"RAR-LAB:SEED"),5)
                self.assertEqual(names.count(b"RAR-LAB:OFFER"),int(i==1 and mode in ("pair","decline","lostreceipt","offertimeout")))
                self.assertEqual(names.count(b"RAR-LAB:FENCE"),int(i==1 and mode in ("pair","lostreceipt")))
                self.assertEqual(names.count(b"RAR-LAB:SHARED"),int(mode=="pair"))
                self.assertEqual(sum(row[3] for row in steps),1+int(not offline))
                self.assertTrue(all(1<=len(row[1])<=10 for row in steps[:-1] if row[1] is not None))
                waits=[row[0] for row in steps[:-1] if row[1] is None]
                self.assertEqual(waits,[b"RAR-LAB:LOCAL"] if mode=="localtimeout" else
                                 [b"RAR-LAB:OFFER"] if i and mode=="offertimeout" else [])
                self.assertFalse(any(cap for tag,_,cap,_ in steps if tag==b"RAR-LAB:SEED"))
                counts.append(sum(row[2] for row in steps))
            self.assertEqual(scope["CAPTURES"][mode], (*counts,0))
        for index,mode in [(2,"pair"),(True,"pair"),(0,"other")]:
            with self.assertRaises(ValueError):
                scope["exchanges"](index,mode,*args)
        for bad in [("123456789","1"*32,b"T"*32,b"S"*32),(*args[:2],bytes(32),b"S"*32),
                    (*args[:2],b"T"*32,b"T"*32),(*args[:2],b"T"*32,b"S"*31)]:
            with self.assertRaises(ValueError):
                scope["exchanges"](0,"pair",*bad)

    def test_framing(self):
        elf = bytearray(1024)
        elf[:7] = b"\x7fELF\x02\x01\x01"
        elf[16:20] = b"\x02\x00\xb7\x00"
        scope["artifact"]("arm64", elf, scope["sha"](elf))
        for arch, data, identity in (("x86_64", elf, elf), ("arm64", elf, elf[:256]),
                                     ("arm64", elf[:512], elf[:512]), ("arm64", bytes(1024), bytes(1024))):
            with self.assertRaises(ValueError):
                scope["artifact"](arch, data, scope["sha"](identity))

    def test_container(self):
        host = dict(NetworkMode="none", ReadonlyRootfs=True, CapDrop=["ALL"],
                    SecurityOpt=["no-new-privileges"], IpcMode="private", LogConfig=dict(Type="none"),
                    Memory=2**31, MemorySwap=2**31, NanoCpus=2_000_000_000, PidsLimit=128,
                    Tmpfs={"/tmp": "rw,nosuid,nodev,size=256m,uid=65532,gid=65532,mode=700"})
        env = ["PATH=/usr/bin:/bin", "LC_ALL=C"] + [k + "=" for k in scope["PROXIES"]]
        cfg = dict(User="65532:65532", Entrypoint=["/usr/bin/taskset"], Cmd=["fixed"],
                   OpenStdin=True, Tty=False, Env=env)
        info = dict(State=dict(Status="created"), Mounts=[], Image="pinned", HostConfig=host, Config=cfg)

        def validate(item):
            scope["validate"](item, "pinned", ["fixed"], "launch")

        validate(info)
        for key, value in (("Memory", 0), ("NetworkMode", "bridge"), ("CapAdd", ["SYS_ADMIN"]),
                           ("Privileged", True), ("Devices", ["/dev/test"]), ("Tmpfs", {}),
                           ("ReadonlyRootfs", False), ("PidsLimit", -1), ("Binds", ["/"])):
            with self.assertRaises(ValueError):
                validate(dict(info, HostConfig=dict(host, **{key: value})))
        for key, value in (("User", "0:0"), ("Env", env + ["TOKEN=secret"]), ("Cmd", ["shell"])):
            with self.assertRaises(ValueError):
                validate(dict(info, Config=dict(cfg, **{key: value})))
        with self.assertRaises(ValueError):
            validate(dict(info, Mounts=["home"]))
        images = json.loads((HERE / "images.json").read_text())
        self.assertNotEqual(images["build"]["id"], images["launch"]["id"])

    def test_audit_reads_only_regular_files_within_the_bound(self):
        import runpy
        read = runpy.run_path(str(HERE/"audit.py"))["read"]
        fixture = HERE/"images.json"
        images = fixture.read_bytes()
        self.assertEqual(read(fixture, len(images)), images)
        for path, size in [(fixture, len(images)-1), (HERE, 4096), (HERE/"no-such-run", 1024)]:
            with self.assertRaises(ValueError):
                read(path, size)

    def test_removal_reference_binds_intervening_tree_and_every_view(self):
        run = dict(source="a"*40, arch="x86_64", second="0a1b2c3d")
        lines = ["SOURCE "+"a"*40, "JOB arm64,0a1b2c3d"]
        for i,(views,_,pages) in scope["REMOVAL"].items():
            for label in views:
                if label=="native":
                    lines.append(f"MODEL {i} {pages} "+"1"*64)
                    lines.append(f"AREA {i} 1,1,0,100,120")
                lines.append(f"IMAGE {i} {label} "+scope["sha"](f"{i}{label}".encode()))
            lines.append(f"TREE {i} "+("b" if i<=2 else "c")*64+" "+("b" if i==1 else "c")*64)
        data=("\n".join(lines)+"\n").encode()
        parse=scope["removal_reference"]
        result=parse(run,data)
        self.assertEqual(len(result[2]["images"]),6)
        for invalid in [data[:100],data+b"\n",data.replace(b"\n",b"\r\n"),
                        data.replace(b"arm64",b"x64"),data.replace(b"0a1b2c3d",b"01234567"),
                        data.replace(b"TREE 3 c",b"TREE 3 d"),
                        data.replace(b"b"*64,b"c"*64),data.replace(b" prior ",b" fresh "),
                        data.replace(b"??uu",b"??UU"),data.replace(b" pasted ",b" docked ")]:
            with self.assertRaises(ValueError):
                parse(run,invalid)

    def test_removal_rejects_replaced_private_state_or_wrong_boot_image(self):
        check=scope["removal_proof"]
        run=dict(records=[{"output":c*64} for c in "aabb"])
        prior=[dict(disk="1"*64,removal=dict(apps_sha256="4"*64,documents_sha256="2"*64))]
        ref={2:dict(before="a"*64,after="b"*64,images=[],widths=[])}
        boot=dict(episode=2,artifact="b"*64,applications="4"*64,documents="3"*64,
                  disk="5"*64,elapsed_ms=list(range(20)),frames=[])
        events=["RAR-APP:IPC-OK","RAR-CONTINUE:NATIVE"]+[f"RAR-LAB:VOLUME-{i}" for i in range(4)]
        events+=["RAR-WORK:SNAPSHOT="+"a"*64]+["RAR-LAB:NEXT"]*14
        events+=["RAR-WORK:SESSION=14,1,0,1","RAR-WORK:SNAPSHOT="+"b"*64,"RAR-LAB:COMPLETE"]
        self.assertEqual(check(run,boot,events,prior,ref)["commits"],1)
        for k,v in [("applications","8"*64),("artifact","a"*64),("documents","2"*64),
                    ("disk","1"*64),("episode",3),("elapsed_ms",[0]*19)]:
            with self.assertRaises(ValueError,msg=k):
                check(run,dict(boot,**{k:v}),events,prior,ref)
        for bad in [events[:3]+events[4:],events[:-1]+["RAR-LAB:NEXT"]+events[-1:],
                    events[:1]+["RAR-ISOLATION:APP-STORAGE"]+events[1:],
                    events[:1]+["RAR-PANIC:worker"]+events[1:],
                    [s.replace("14,1,0,1","14,0,0,1") for s in events]]:
            with self.assertRaises(ValueError):
                check(run,boot,bad,prior,ref)

    def test_native_client_requires_the_task_and_exact_fault(self):
        check=scope["removal_proof"]
        run=dict(scenario="clients",records=[{"output":c*64} for c in "aabb"])
        prior=[dict(disk="1"*64,removal=dict(apps_sha256="4"*64,documents_sha256="2"*64))]
        ref={2:dict(before="a"*64,after="b"*64,images=[],widths=[])}
        boot=dict(episode=2,artifact="b"*64,applications="4"*64,documents="3"*64,
                  disk="5"*64,elapsed_ms=list(range(38)),frames=[])
        events=["RAR-APP:IPC-OK","RAR-CONTINUE:NATIVE"]+[f"RAR-LAB:VOLUME-{i}" for i in range(4)]
        events+=["RAR-WORK:SNAPSHOT="+"a"*64]+["RAR-LAB:NEXT"]*30
        events+=["RAR-WORK:SESSION=30,2,0,1","RAR-CLIENT:4,24,7,1,1024,2000000",
                 "RAR-LAB:CLIENT-CHECK","RAR-ISOLATION:NATIVE-DISPLAY","RAR-CLIENT:RETIRED",
                 "RAR-LAB:RETURN","RAR-APP:NATIVE-RESUMED",
                 "RAR-WORK:SNAPSHOT="+"b"*64,"RAR-LAB:COMPLETE"]
        self.assertEqual(check(run,boot,events,prior,ref)["client"]["requests"],24)
        for i in range(36,len(events)-1):
            with self.assertRaises(ValueError):
                check(run,boot,events[:i]+events[i+1:],prior,ref)
        for old,new in [("4,24","5,24"),("7,1,1024","25,1,1024"),("7,1,1024","250,250,1024"),
                        ("24,7","25,7"),("1024,","0,"),("NATIVE-DISPLAY","APP-STORAGE")]:
            with self.assertRaises(ValueError):
                check(run,boot,[s.replace(old,new) for s in events],prior,ref)

    def test_audit_inputs(self):
        import runpy
        audit = runpy.run_path(str(HERE/"audit.py"))
        pin, source = "a"*40, "e"*40
        r = dict(arch="arm64", scenario="apps_x64", controller=pin, source=source,
                 nonce="88888888", second="eeeeeeee", volume="1"*32, passed=True,
                 records=[dict(phase=name) for name in ("build-a", "build-b", "launch")])
        self.assertEqual(audit["profile"](r, pin, source), ("arm64", "apps_x64"))
        for key, value in (("arch", "aarch64"), ("scenario", "apps_arm"), ("source", pin),
                           ("passed", 1), ("controller", source), ("records", r["records"][:2]),
                           ("second", r["nonce"]), ("nonce", "1"*9), ("volume", "X"*32)):
            with self.assertRaises(ValueError, msg=key):
                audit["profile"](dict(r, **{key:value}), pin, source)
        with self.assertRaises(ValueError):
            json.loads('{"passed": false, "passed": true}', object_pairs_hook=audit["unique"])
        r["images"] = {k:{"tools":{}} for k in ("build", "launch")}
        scripts = {"packer":"pack", "guard.py":"g", "build.py":"make",
                   "launch.py":"test", "app_frames.py":"taps"}
        record = {"phase":"launch", "input":"image"}
        self.assertEqual(audit["program"](r,scripts,record,0),
                         "g\ntest\nguard({})\ntaps\nlaunch('arm64','apps_x64','image','88888888',"
                         "'eeeeeeee','11111111111111111111111111111111')")
        self.assertEqual(audit["program"](r,scripts,dict(record,phase="build-a"),0),
                         "g\nmake\nguard({})\nbuild('arm64','pack',True)")
        self.assertEqual(audit["program"](dict(r,scenario="boot"),scripts,
                                          dict(record,phase="build-b"),0),
                         "g\nmake\nguard({})\nbuild('arm64','pack',False)")

        test=dict(r,scenario="clients",third="12345678",
                  records=[dict(phase=k,output="0"*64) for k in
                           ("build-a","build-b","native-a","native-b","launch")])
        scripts["removal.py"]="rotate"
        self.assertEqual(audit["profile"](test,pin,source),("arm64","clients"))
        for phase,option in [("build-a","True"),("native-a","False")]:
            self.assertEqual(audit["program"](test,scripts,dict(record,phase=phase),0),
                             f"g\nmake\nguard({{}})\nbuild('arm64','pack',{option},False,True)")
        rotate=audit["program"](test,scripts,record,5)
        self.assertIn("\nrotate\nremoval('arm64', 5, ",rotate)
        self.assertTrue(rotate.endswith(", True)"))
        test=dict(r,scenario="routes_x64")
        self.assertEqual(audit["profile"](test,pin,source),("arm64","routes_x64"))
        self.assertEqual(audit["program"](test,scripts,dict(record,phase="build-a"),0),
                         "g\nmake\nguard({})\nbuild('arm64','pack',True)")
        scripts["routes.py"]="journey"
        self.assertIn("\njourney\nlaunch('arm64','routes_x64',",
                      audit["program"](test,scripts,record,0))

        test=dict(r,scenario="cards_arm64")
        scripts["postcards.py"]="letters"
        self.assertEqual(audit["profile"](test,pin,source),("arm64","cards_arm64"))
        self.assertIn("\nletters\nlaunch('arm64','cards_arm64',",
                      audit["program"](test,scripts,record,0))
        self.assertEqual(audit["program"](test,scripts,dict(record,phase="build-a"),0),
                         "g\nmake\nguard({})\nbuild('arm64','pack',True)")
        test=dict(r,scenario="send_x64")
        scripts["sends.py"]="notes"
        self.assertEqual(audit["profile"](test,pin,source),("arm64","send_x64"))
        self.assertIn("\nnotes\nlaunch('arm64','send_x64',",
                      audit["program"](test,scripts,record,0))
        test=dict(r,scenario="look_arm64")
        scripts["look.py"]="consent"
        self.assertEqual(audit["profile"](test,pin,source),("arm64","look_arm64"))
        self.assertIn("\nconsent\nlaunch('arm64','look_arm64',",
                      audit["program"](test,scripts,record,0))
        test=dict(r,scenario="pack_x64")
        scripts["packing.py"]="checklist"
        self.assertEqual(audit["profile"](test,pin,source),("arm64","pack_x64"))
        self.assertIn("\nchecklist\nlaunch('arm64','pack_x64',",
                      audit["program"](test,scripts,record,0))
        scripts["pair.py"]="linked"
        scripts["forward.py"]="combined"
        for mode in scope["FORWARDS"]:
            different=dict(r,scenario=mode,peer="x86_64",third="22222222",other_volume="3"*32,paired_review=1,
                           writer="abcd5678",packed=[1024,2048,4096],
                           records=[dict(phase=k,output="0"*64) for k in
                                    ("build-a","build-b","peer-a","peer-b","writer-a","writer-b","launch")])
            self.assertEqual(audit["profile"](different,pin,source),("arm64",mode))
            plan=audit["program"](different,scripts,record,1024)
            self.assertIn("\nnotes\nlinked\ncombined\nforward('arm64', (1024, 2048, 4096),",plan)
            self.assertTrue(plan.endswith(", "+repr(mode)+")"))
            for phase,flag in [("build-a","False"),("writer-b","True")]:
                job=audit["program"](different,scripts,dict(record,phase=phase),0)
                self.assertTrue(job.endswith("build('arm64','pack',"+flag+")"))
            for update in (dict(writer=different["nonce"]),dict(packed=[2048,1,1024]),dict(packed=[1024]),
                           dict(records=different["records"][:5]),dict(verification=False,paired_review=True)):
                with self.assertRaises(ValueError):
                    audit["profile"](dict(different,**update),pin,source)
        for mode in scope["PAIRED_CASES"]:
            different=dict(r,scenario=mode,peer="x86_64",third="22222222",other_volume="3"*32,paired_review=1,
                           records=[dict(phase=k,output="0"*64) for k in
                                    ("build-a","build-b","peer-a","peer-b","launch")])
            self.assertEqual(audit["profile"](different,pin,source),("arm64",mode))
            self.assertTrue(audit["program"](different,scripts,record,10).endswith(", "+repr(mode)+")"))
            for update in (dict(paired_review=True),dict(paired_review=0),dict(peer="arm64"),
                           dict(other_volume=different["volume"]),dict(third=different["nonce"])):
                with self.assertRaises(ValueError):
                    audit["profile"]({**different,**update},pin,source)

        test=dict(r,scenario="recovery")
        self.assertEqual(audit["profile"](test,pin,source),("arm64","recovery"))
        self.assertEqual(audit["program"](test,scripts,dict(record,phase="build-a"),0),
                         "g\nmake\nguard({})\nbuild('arm64','pack',False,True)")

    def test_interrupted_proof(self):
        import base64
        check=scope["recovery"]
        run={"nonce":"12345678"}
        rgb=bytes(range(256))*1800
        head=b"P6\n320 480\n255\n"
        pixels=[head+rgb,head+rgb[::-1]]
        proof=b"".join(pixels)
        disk="1"*64
        start=["RAR-APP:IPC-OK"]+[f"RAR-LAB:VOLUME-{i}" for i in range(4)]
        end=["RAR-LAB:RECOVERY-VIEW","RAR-LAB:COMPLETE"]
        writer=start+["RAR-RECOVERY:FIRST","RAR-RECOVERY:SECOND","RAR-BLOCK:UNCERTAIN",
                      "RAR-RECOVERY:OFFLINE-DRAFT"]+end
        reader=start+["RAR-DATA:PRIOR=12345678","RAR-RECOVERY:READ-ONLY"]+end
        boot=dict(disk=disk,frames=[base64.b64encode(pixels[0])],elapsed_ms=[1,2,3,4,5,765,780])
        after=dict(boot,frames=[base64.b64encode(pixels[1])])
        self.assertTrue(check(run,boot,writer,[],proof)["draft"])
        self.assertTrue(check(run,after,reader,[boot],proof)["read_only"])
        for record,events,prior,reference in [
                (boot,writer,[],proof[::-1]),(boot,writer,[],proof[:-1]),
                (dict(boot,elapsed_ms=list(range(7))),writer,[],proof),
                (boot,writer[:7]+writer[8:],[],proof),
                (boot,reader,[boot],proof),(dict(after,disk="2"*64),reader,[boot],proof),
                (after,start+["RAR-DATA:PRIOR=00000000"]+reader[6:],[boot],proof)]:
            with self.assertRaises(ValueError):
                check(run,record,events,prior,reference)

    def test_measured_limits(self):
        import runpy
        validate = runpy.run_path(str(HERE/"audit.py"))["limits"]
        settings = dict(Memory=2**31, MemorySwap=2**31, NanoCpus=2_000_000_000, PidsLimit=128,
                        Ulimits=[dict(Name=n, Hard=v, Soft=v) for n, v in (
                            ("cpu",90),("fsize",33554432),("nproc",128))],
                        Tmpfs={"/tmp":"rw,nosuid,nodev,size=256m,uid=65532,gid=65532,mode=700"})
        validate(settings)
        for key in settings:
            with self.assertRaises(ValueError, msg=key):
                validate(dict(settings, **{key:0}))

    def test_replay_identity_and_framing(self):
        sample = dict(scenario="apps_x64", source="f"*40, nonce="12345678", second="fedcba98")
        header = "SOURCE " + "f"*40 + "\nJOB x64,12345678,fedcba98\n"
        row = "MODEL 1 " + "0"*64 + "\n"
        def parse(data):
            return scope["host_measurements"](data.encode("ascii"),sample)
        self.assertEqual(parse(header+row)[1], {"model":"0"*64})
        for bad in [header+row.rstrip(), header+row.replace("\n","\r\n"), header+row+"\v",
                    header+row+row, header+row.replace("MODEL", "RASTER"),
                    header+row.replace("MODEL 1", "RASTER 1 model"),
                    header+row.replace("MODEL 1", "MODEL 1 data"),
                    header.replace("x64", "arm64")+row, header.replace("fedcba98","12345678")+row,
                    header.replace("f"*40, "c"*40)+row, header+row*100]:
            with self.assertRaises(ValueError):
                parse(bad)


if __name__ == "__main__":
    unittest.main()
