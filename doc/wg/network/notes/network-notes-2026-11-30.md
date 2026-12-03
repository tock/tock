# Tock Network WG Meeting Notes

- **Date:** November 30, 2026
- **Participants:**
    - Branden Ghena
    - Leon Schuermann
    - Amit Levy
- **Agenda:**
    1. Updates
    2. BLE Connection HIL
- **References:**
    - [BLE Connection TRD PR](https://github.com/tock/tock/pull/5377)
    - [BLE Connection PR](https://github.com/tock/tock/pull/5386)
    - [BLE HCI PR](https://github.com/tock/tock/pull/5379)


## Updates
- None


## BLE Connection HIL
 * Amit: We've had BLE advertising forever. On nRF52 and Apollo boards. But no successful efforts at connection-oriented BLE upstream. Two concurrent efforts to do this, that are complementary.
 * Amit: Two layers at which radios expose BLE interface. One is nRF52 style, which is probably only the nRF52 that does this. Probably nRF53/54 too. Low-level control of the radio. Enables hardware to do 15.4 AND Bluetooth, since it's just hardware control.
 * Amit: Other style is either in hardware or some firmware blob, Bluetooth is exposed as a high-level interface. For example the HCI - Host Controller Interface.
 * Amit: So Leon's attempt to do HCI is more general and works on other boards, like ESP32-C3. Probably Apollo? https://github.com/tock/tock/pull/5379
 * Leon: ESP provides HCI in Firmware. Nordic Softdevice also provides HCI, although it's a tiny bit different
 * Amit: Most common setup, which isn't true for either of these, is a separate MCU running firmware which does the radio stuff.
 * Amit: On the ESP32, real radio hardware is exposed but totally undocumented, and then you load closed firmware on it. The TI chips are similar, many have a separate MCU on-die. There's docs somewhere, but not publicly. Only available for a payment to TI. Nordic does have Softdevice which has an HCI-like interface. Radio is very well documented though.
 * Leon: Main difference is documentation of the radio.
 * Amit: So, these efforts are complementary because you don't do low-level radio implementation for chips that don't document that. Plus, I had also realized that probably the right high-level interface is something like HCI, even in the kernel. So these are going towards having some unified HCI-like interface in the kernel. Not clear what process interface looks like yet.
 * Amit: So my PRs are for low-level raw radio control. https://github.com/tock/tock/pull/5386
 * Amit: I even removed stuff like L2CAP and GAP. We need them and want something HCI-like for them, rather than low-level control.
 * Leon: L2CAP is layered on top of HCI.
 * Amit: No, that's not right. L2CAP is a layer that hosts can talk to and ATT is on top of L2CAP. GAP spans layers. HCI has interfaces for all of these. What I had originally done was separate interfaces for each of these, but that's not exactly what we really want. So that got compacted into some test-board stuff.
 * Amit: So, in the end where my capsule ends is a Connection Manager that exposes read/write of link-layer packets. One would have to do L2CAP on top of it, and ATT on top of that. We'd want to combine these.
 * Amit: I don't have an HCI thing yet. That's a generic protocol for speaking between a Host and a Bluetooth Controller. My thing never included HCI.
 * Amit: I do have some basic L2CAP and ATT stuff, but just for testing. I removed them so that this PR doesn't take a stand on what they should look like. To keep this PR smaller and easier to merge.
 * Amit: We will want an interface that both nRF52 and non-nRF52 can implement that provides generic HCI. And that'll come later.
 * Branden: What is the HIL then?
 * Amit: The HIL is for timing and interfacing with connection events. Narrow HIL. Philosophy is that there are a small set of things that ought to be hardware-specific. That is low-level timing of when a connection event starts and when things happen within a connection event. So the interface is time and channel to start a connection event, and has two buffers for transmission. One is an outstanding data frame, one that hasn't been acknowledged yet. The other buffer is the next thing to send.
 * Branden: So you can buffer a second thing, and if all goes well that second will get sent. If there was a NACK, then you'll resend the first thing.
 * Amit: Timing is hard enough that you need to do hardware-specific stuff. On the nRF that's PPI and timers. Above this HIL is channel-hopping and link-layer packetization. Types of packets, framing/ack. CRCs.
 * Leon: This makes sense to me. A miscommunication from previously: below HCI/H4 your controller needs to be aware of channel hopping and timing. But I don't think the controller needs to be aware of whether the HCI packet it receives has L2CAP or HCI or GAP.
 * Amit: Correct. It does not. Well, define Controller.
 * Leon: If we have a stack that has an HCI layer. The stuff that lives below that boundary closer to the link is the Controller
 * Amit: And that Controller doesn't have to care about byte contents of the packet. It does need to determine timing between different types of commands or packets though.
 * Leon: Right. It makes sense to me that we have a connection HIL.
 * Amit: It's possible that the TRD is overkill. Or should be rolled into a larger one. Combined into a larger Bluetooth TRD as a tiny subsection of handling this raw-radio chips. Then the HIL should be pretty narrow. The specifics of timing for these connections and how it gets implemented leads to a somewhat peculiar HIL. You wouldn't design it like this without having dealt with the specific chips.
 * Leon: An adversarial stance, two things are hard about understanding this. Because we're creating our own layers here and drawing a boundary that isn't well-defined in the Bluetooth spec, it's hard to judge whether this is a sufficiently general interface that's applicable to more than one chip. The other thing is that I'm having a hard time reasoning about what the remaining gap to a standard like HCI is.
 * Amit: One at a time, it's indeed hard to be general. Not much other hardware like this. Hand-wavy argument I have is that this is scoped to stuff that really needs to happen close to hardware due to timing sensitivity. So the idea is that any reasonable hardware which could implement Bluetooth either does this in hardware or has an interface like this.
 * Amit: The choices you have to make are hardware-specific. Like you have to do timing using specifically a clock that's got up to a limited amount of loss. If you want to go into deep sleep you have to use a different clock, but be clear about what the potential loss is there. Inter-frame timing is exactly 150 us, and needs to be precise. Really ought to be done in an interrupt handler. So it really ought to be in the hardware and minimized so you don't need _more_ in the hardware.
 * Leon: The justification of this HIL as a kernel HIL rests on the assumption that we might in the future encounter another chip that has a different radio implementation but still is below the HCI level. So we can reuse a bunch of additional code in the kernel to bridge this to HCI.
 * Amit: Yes, I would say that's sort-of the justification of it being a HIL. Otherwise it could be just a trait that the capsule has and the nRF uses.
 * Leon: Yeah. We've had this issue with a couple of other HILs in the past. Always ugly when we have a sample-size of one. Can't tell what's general and what's chip-specific. So the bar for merging some of this is much lower if this is just an nRF5X trait.
 * Amit: Definitely shouldn't be there. Because the majority of the complex algorithms shouldn't be in a chip. But it could be a trait in a capsule that the nRF depends on
 * Leon: But we've wanted to avoid chips depending on capsules.
 * Amit: Could work around that so chip doesn't have to depend on all capsules.
 * Leon: I do think it's a daunting task to anticipate all future chips. Radios are so bespoke. So I don't think the HIL has to be general, but I'm asking if it should be a real Kernel HIL.
 * Amit: Yeah. Other side here is that probably the BLE advertising HIL should either go away entirely or move to a similar place. And should be revised or combined with this. In the PR they are linked together. Because you need advertising and connection stuff to collaborate. Because BLE advertising is a HIL, this also needs to be a HIL. I'm in favor of revising that significantly. For the purpose of this incremental PR, that would be a lot of additional changes though.
 * Leon: I understand. Maybe just a comment in this and BLE advertising file that labels it as an experimental HIL mostly targeting nRF5X. That should then lower the bar of reasoning about how general this is.
 * Leon: It would also be nice if we had an idea of what the additional layers and complexity are to bridge this towards HCI.
 * Amit: Roughly the answer is that HCI HIL doesn't actually expose HCI. It just exposes transmit/receive of arbitrary buffers. So there's nothing we have yet that says "this is what HCI is".
 * Amit: I'd generally reject that hosts should create their own custom HCI packets and transmit them. Instead it should have the shape of the HCI protocol as an interface
 * Leon: As Rust structs.
 * Amit: Yes
 * Leon: For my particular deployment, my implementation is extremely lazy in many ways. I don't need to worry about the controller because Expressif has done that. And their canonical interface is byte buffers. They use the HCI encoding that's standardized.
 * Amit: And your use case is libraries in userspace that are designed to work over UART or whatever to serialize HCI. And not set up advertising in the kernel or have an OTA update in the kernel, or whatever.
 * Branden: You could still use it in the kernel with Marshall's Userspace Services PR!
 * Leon: If we want the kernel interface to be decoded/deconstructed HCI, there's a question about how to handle both sides speaking encoded HCI. NimBLE encodes HCI, but we'd have to deconstruct that and then reconstruct it in the kernel to use a general HCI interface.
 * Amit: You can't virtualize or share HCI without interpreting it anyways. And virtually no OS exposes HCI directly to applications. Linux uses dbus. Android has some special interface. HCI directly to applications is useful on a single application-board.
 * Branden: Or for a Bluetooth service, like a Thread service. With IPC
 * Leon: Yeah, that was my intent.
 * Amit: And that's still the same work. Applications over IPC using the service still need to send HCI interface commands, or else you send encoded HCI packets over IPC.
 * Leon: Got it. Assuming we had the time and effort for a rich Bluetooth Host stack in the kernel, does that mean there's never a role for using an existing Host implementation like MyNewt or NimBLE.
 * Amit: Not sure. MyNewt is on top of the Softdevice.
 * Amit: The Host stack is large, including stuff above HCI protocol. I don't know.
 * Leon: The reason I'm asking about this. It's awesome to have a fully open-source controller implementation in Tock. But having looked at the NimBLE source code, creating our own Host stack with a proprietary interface carries a lot of hubris.
 * Amit: I'm not really suggesting a proprietary interface. It's still driven from HCI and I think it's relatively straightforward to deserialize HCI into Rust. But if we ever care to share a Bluetooth connection in a way that doesn't allow application to trample each other, you _need_ to deserialize HCI anyways.
 * Leon: Don't you need a Host that multiplexes above HCI?
 * Amit: You can do it, because you can implement a virtual controller that queues requests.
 * Leon: Okay, a bunch of competing thoughts here. Decapsulating HCI itself is pretty simple. It carries little structure and mostly byte buffers. I'm fine doing that decapsulation. Does raise some interesting Rust buffer concerns, going all the way back to PacketBuffers.
 * Leon: Do you think it's reasonable for a follow-up PR to create an HCI layer to help us reason about the complexity?
 * Amit: Not totally unreasonable.
 * Leon: So backing up, my critique of this PR is that it's hard to reason about because I can't visualize the complexity for the future kernel interface that will be built on top of this.
 * Amit: Okay. The complexity depends on the kernel interface. If it's a bunch of Rust functions for higher-level Bluetooth stuff. For example, a stack of capsules with a GATT server on top. That's roughly a thousand lines of code.
 * Leon: And if we remove the Host from this and just expose HCI it's smaller, right?
 * Amit: HCI covers a lot of functionality. And the functionality required for GATT is not that complicated once you have connections. Deserializing and reserializing and interpreting an over-the-wire protocol would be more complicated.
 * Leon: What I think would be really neat as a checkpoint for the nRF Bluetooth implementation would be to take an existing Host stack in libtock-c, like MyNewt NimBLE, and use that to battle-test the controller and develop the controller first. So for the first milestone, we wouldn't implement any of the Host-side logic in the kernel. Instead we'd drive the controller to be a fully-featured controller.
 * Amit: Calling it a Controller and Host is not required as a distinction. That's just for HCI things that have Bluetooth radios plugged into a Linux machine over USB.
 * Amit: We don't even need libtock-c MyNewt. Instead, let's expose HCI over UART/USB. Which should be usable as a Bluetooth radio for Linux.
 * Leon: I think HCI over UART or to userspace are about the same. The reason I'm asking for this is to think about what a reasonable kernel interface is. Something HCI-like generalizes pretty well. So we should try not to look at things that are traditionally associated with Host, since they're above that boundary.
 * Amit: Yes. I agree with that
 * Leon: For me, that would make it easier to see the full scope of this PR. That's a pretty standardized interface, and we can reason about it being pretty generic.
 * Leon: All of your PR seems totally reasonable. But also as long as it works, it's great. I more worry about whether it eventually terminates in an interface that's standard and usable.
 * Branden: Doing something like NimBLE in Userspace makes sense to me. That's the parallel of OpenThread.
 * Leon: And I have some NimBLE stuff working. I can push that. That would make the nRF immediately usable. Then we could think about virtualization and kernel interfaces later.
 * Amit: I worry that that makes HCI to applications the route. Which is a problem.
 * Branden: HCI to applications is a good parallel for OpenThread. Why was that good enough for OpenThread but not for Bluetooth?
 * Amit: Also a problem for OpenThread. Result of two things. One that Thread is less standardized than Bluetooth. And that taking OpenThread was the best thing we could come up with. But OpenThread is only usable with IPC or from a single C application. Even IPC requires standardizing some interface. So this is just expedient, not a full answer
 * Leon: I think that's reasonable. But the two thoughts I have. 1) That might be a worthwhile tradeoff and we could still push for a better interface later. Just running in C is a major milestone and success story. So it would be a shame if we didn't make progress on Bluetooth because implementing a full stack in the kernel.
 * Amit: But I can give a GATT stack that's usable by applications tomorrow. Pretty easy.
 * Leon: In that case, let's just do HCI because we know we can utilize that. And then do GATT on top of that immediately. So if you can get to a reasonable subset of Host immediately, then keep going.
 * Amit: Literally I had that yesterday. That part's not hard. The difference between the 90% of HCI that most applications use and the remaining 10% is quite large. And most of that shouldn't be part of what applications do anyways. Like handling pin requests pairing codes and secure bonding.
 * Leon: The other offer I was going to make. I'm fine keeping all of the NimBLE and HIL stuff I'm proposing as PRs and downstream. If the real worry is that by having it upstream people will never get off of it
 * Amit: No no. I liked what you suggested. I just didn't want HCI exposed to other kernel components. So phase 1 is getting HCI working end-to-end. But then we need to keep going on interface question.
 * Leon: Perfect. It would be great to not have huge apps and an IPC interface.
 * Branden: In my opinion, there's something really useful about getting NimBLE in an application working. Because then BLE connections really work in Tock. Doing the full Host stuff would be great, but I'm worried that if we suddenly get busy with other things it might stagnate instead of complete. So having something that works is valuable.
 * Amit: If expedient completeness is a goal, then it shouldn't be HCI. It should be GATT server capsule plus a simple system call interface. Would look a lot like BLE advertising. Would work, but wouldn't be general.
 * Leon: That would be expediency for a large subset but not all applications. For example, my slide clicker wouldn't work with that interface because it needs secure bonds, which can't be trivially detached from NimBLE.
 * Amit: Needs is strong. You could have connected without secure bonding.
 * Leon: I tried that! I think no major OS supports mouse/keyboard inputs without it. I might be missing something, but it didn't work.
 * Leon: So if we can push this to a place where we can test it with a Linux host or NimBLE host or whatever, that would be great.
 * Amit: NimBLE is fine. We just get less testing mileage than HCI over UART. But that still seems like a good thing.
 * Branden: What's the next step for us? What should we look at?
 * Amit: Nothing to wait for. I think the idea is still to merge the Connection PR now, then do HCI stuff on top of it.
 * Leon: And make it clear that the HIL is experimental for now. A comment in the HIL file.
 * Branden: Okay, we should look at #5386 and then use the TRD #5377 for understanding.
 * Amit: Yes. And what should we do with the TRD eventually? Move it into a larger Bluetooth TRD
 * Leon: This is sort-of documentation on how to implement for the nRF. It would be good to have a larger Bluetooth TRD.
 * Amit: I think the purpose of a concurrent TRD is to have a place separate from the incremental PRs to iterate on design. Doesn't have to merge right away
 * Leon: So keep it open and iterate on it.
 * Branden: Also TRDs, in my opinion, could be a folder with a collection of documents rather than one big document. So we could do that for a Bluetooth folder.
 * Amit: Could be an informational TRD instead. Really just need to document the interface well and justify it

