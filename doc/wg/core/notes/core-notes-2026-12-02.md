# Tock Core Call Notes 2026-12-02

## Attendees

- Branden Ghena
- Leon Schuermann
- Johnathan Van Why
- Amit Levy
- Pat Pannuto
- Brad Campbell


## Updates
### Tock Registers
 * Johnathan: We have a few PRs open on Tock-Registers with changes to make before 2.0. List is getting longer
 * Johnathan: Working on migration now. Running into some issues, for example driver constructors are becoming unsafe on the basis of "you're running this on the right chip". We discussed solutions, but never implemented them.
 * Johnathan: I'm working on an automatic migration tool too. It's going to do the most repetitive stuff, but still expect manual human effort to fix edge cases and compiler errors. I thought this was almost done, but I realized things were broken and too complex, so I am making revisions.
 * Johnathan: We originally had a plan of working crate-by-crate to update stuff. But that's not working as well as hoped. Some creates are dependent on bitfields from other crates, which means both need to be switched at the same time.
 * Branden: Couldn't you briefly have two tock registers, one under a different name?
 * Johnathan: Yes. I was hoping to avoid that complexity
### Register Bitfields Interface
 * Branden: Question for Johnathan. The Ferrous Systems blog post you shared that talks about ways to use registers in Rust. https://ferrous-systems.com/blog/hardware-access-rust/#tock-registers It mentions that one of the issues with Tock registers is that it's hard to autocomplete types. I am curious if that's easier to do with the rewrite or has changed at all. You can imagine each register having a separate type for its function call argument so that only the correct bitfield parameters are used within it, which would make autocomplete better.
 * Johnathan: Could be reworked as part of a bitfields update. That hasn't happened yet.
 * Branden: Reasonable. What I'm asking for makes sense though?
 * Johnathan: Makes sense. I'm worried about changing ergonomics for bitfields, and making sure everyone agrees on it
 * Branden: Okay. I think this sounds like a mostly orthogonal change though. Something that could happen later
 * Johnathan: Yes
### Network Working Group
 * Branden: Network working group met this week. Amit presented to Leon and I about the BLE work he's done. There are PRs open now for a TRD and a HIL for interfacing with BLE. There were discussions about the interfaces and where this is going, the notes will be up soonish. Biggest deal is just that Tock BLE connection support is working for Amit on the nRF52, and there's work to make that generic for other microcontrollers too.
 * Leon: I also have the proprietary Expressif BLE stack working in Tock via Omniglot. In the long term, we'll want interfaces for different microcontrollers to be shared so that arbitrary BLE applications can work on multiple different underlying implementations


## Register Map Real Type Naming
 * Johnathan: Register map has a representation for a register block. It generates a trait called interface, and a type called Real. The Real type implements the trait and is used for Real hardware.
 * Johnathan: The name Real isn't great. And it slipped through from prototypes without getting questioned. Brad's questioning it now, and is proposing renaming the type. And also the MMIO type.

Relevant snippet from Brad:

```Rust
register_map_mmio32! {
    spi_registers {
        0 => enable: Enable::Register { Write },
    }
}

register_bitfields! [u8,
    Enable [ EN OFFSET(0) NUMBITS(1) [] ],
]

fn enable() {
    let regs = spi_registers::__A__::new(__B__::new(0x1000_0000));

    regs.enable().modify(Enable::EN::SET);
}
```

 * Brad proposes "Registers" For "__A__" and "MmioAddress" for "__B__"
 * Johnathan: I think his names are better, but I'm curious if it's worth making the change
 * Pat: I do recall debating the Real name a while ago. I thought that was on a call? Would have to find that
 * Branden: I think I recall discussing this too, and I thought the word Real wasn't leaking out of internal tock registers implementation. Maybe I'm wrong?
 * Johnathan: That is wrong. Drivers will need to use it.
 * Leon: In Tock Registers the thing that was weird to me was the default type argument. Normally you want real hardware, so the default wants Real by default. But the word doesn't tell the reader anything. It's mostly a surprise for newcomers, but not really harmful once you understand it.
 * Pat: I can't find former reference to it, so we will have to revisit the discussion fresh.
 * Branden: Brad sent an email and suggested naming Real to Registers. That seems reasonable to me
 * Pat: Or we could call it Hardware or HardwareRegisters. As Registers could be real or mocks.
 * Leon: And taking an adversarial direction, the trait that abstracts over this might just be called Registers.
 * Johnathan: I do like Hardware somewhat. I am avoiding naming anything Registers, as everything is "registers". This could be the right time to use it.
 * Brad: This is the UI. It's what users see. So we could carefully think about this. Shouldn't be from a how it was developed standpoint. We should give the best UI to this primary usecase, even if that sacrifices other things. We want people to use this and for it to be as clear, readable, and intuitive as we can.
 * Branden: I do like HardwareRegisters
 * Brad: I think Registers are the default. It's just the Registers. For things that are fake or mocks you can call them MockRegisters or Fake Registers.
 * Johnathan: Are Ports registers? That might be why I would want Hardware.
 * Pat: Eh. Registers is confusing in the backend. Sometimes not literally existing registers. Port I/O space is just a separate memory space for hardware.
 * Pat: What is the Register trait? That exists as a thing, right?
 * Johnathan: It represents a single scalar, like a u32. It's part of the machinery that lets you work the data type of individual registers.
 * Pat: Not having anything named Registers in Tock Registers seemed reasonable. If you wanted an alternative word for that trait, what would it be? I didn't follow that example.
 * Johnathan: I didn't have a better name. In Tock Registers, every type is actually a reference or pointer to real hardware. A register is a thing that refers to an individual scalar. It could be embedded in a register array or register block. But if it has a data type, then it is a register.
 * Pat: What would it be without a data type?
 * Johnathan: Nothing. That's the only thing in the Register trait.
 * Pat: Everything has a data type though?
 * Johnathan: Register arrays have an element type and Register blocks don't have a type.
 * Brad: It's singular though. So there's no real conflict. Register vs Registers.
 * Johnathan: The conflict is that this is the ... (cut off)
 * Pat: Is Storage the equivalent term?
 * Johnathan: They don't necessarily store state.
 * Brad: But the Register interface isn't really public. No one has to see that.
 * Pat: Is it purely within the macro, or is it seen?
 * Johnathan: It would be seen if you want to write a function that ran on multiple different registers. Mostly internal though.
 * Pat: Like if you're picking which channel you operate on, so you have multiple copies of the same register?
 * Johnathan: Yeah. Something like a GPIO pin maybe.
 * Pat: If we're renaming things, we should rename this Register thing as well. But less important. Maybe IndividualRegister
 * Pat: Circling back, Brad's making the case that Registers is the term that makes the most sense, since this is a reference to the real registers that are out there in the world.
 * Brad: Yeah, that feels natural to me. You use register_map and it gives you Registers. You say SPI but there could be a VirtualSpi or SoftwareSpi.
 * Pat: In Brad's example, there's also "B", which is mmio32 right now. But Brad proposed MmioAddress
 * Brad: I looked at that and though "what does it mean to create a memory-mapped input/output". To create registers you need to give it an _Address_
 * Pat: This is where ARM brain hurts us. Registers are not just a generic address, they're some handle. Could be Port I/O. Different types of handle. You pass in the handle that lets you make a Register Map on top of it.
 * Johnathan: Port Mapped I/O is still just an address though.
 * Brad: That's reasonable. I was just caught off-guard with creating a "mmio". And I wanted to check that that is intuitive.
 * Pat: Is there anything other than "from addr" that you'd use to create an MMIO?
 * Johnathan: From Addr wouldn't work on CHERI. So there would be a separate function
 * Pat: If we only created it from an address, then it would only be an address. But if they could also come from other things, then there's not one unified New that makes sense.
 * Johnathan: Actually, taking that back. CHERI has to be a different bus type entirely. But there is a New that takes a pointer.
 * Brad: You said "Ref", which is reminiscent to StaticRef. That feels reasonable to me. It would be Mmio32Ref
 * Pat: That makes sense to me
 * Johnathan: A little awkward without the lifetime. Almost want Ptr instead of Ref
 * Pat: When I see Pointer, I think someone has to validate the pointer.
 * Brad: That makes sense. I could teach somebody that.
 * Leon: Does the Mmio32Ptr here allow safely accessing through the pointer?
 * Johnathan: No. Because it has no idea what it's point at.
 * Pat: So for "B", we want to go with `Mmio32Ptr`.
 * Pat: So let's go back to "A"
 * Leon: In the macro where you define the register_map, you specify an underlying bus. By default that's an MMIO bus, so it's constructed over an MMIO Address. But for x86 that bus is a Port. So is there a name that refers to a reference on a bus that we can use here? When we create a mock device, we're creating an instance on a Mock bus.
 * Johnathan: When you Mock, you're faking the device, not a bus. Bus completely disappears for Mocks.
 * Leon: We could do Physical. No, that would get too confusing.
 * Leon: We have the problem where we're emitting one type name regardless of the bus. HardwareRegisters would be appropriate for MMIO, but not for PMIO. Is there a way we could make that name more specific?
 * Johnathan: If the cortex-m crate defines a set of registers, that type needs to be consistent for all register in the project
 * Leon: Aren't you creating a top-level struct that drivers can reference?
 * Johnathan: If you reference a type in another crate, they need to match
 * Leon: The definition governs the type, and users have to use that type name. That's equivalent to defining a struct manually instead of using a struct.
 * Pat: But you're going down the rabbit hole of unique names for everything. At some point you're introducing name complexity for things that are aliases under the hood.
 * Leon: Makes sense. I'm being adversarial about the naming. It would probably mean a bunch of dynamism we don't want to have.
 * Leon: I can really get behind HardwareRegisters if we're talking about MMIO, but not Ports.
 * Branden: I always thought of them as called Port Registers
 * Pat: They're just called Ports actually
 * Brad: But we Registers way more than Ports. So I'm okay making that a little clunky.
 * Pat: You use mmio to talk to registers. Sometimes you talk to ports though and they are different things. You need one type that's "I'm talking to registers or ports". You can also do weird things with memory and make a map over that, which isn't really MMIO either.
 * Leon: CSRs are not MMIO registers.
 * Brad: We call it Tock Registers though. That's what we want for like 95% of the uses.
 * Branden: I think if you call it csr::registers or spi::registers or port::registers no one is confused. USB weird memory thing would be weirder, but rare.
 * Branden: So I support Registers or HardwareRegisters. Be clear that it's registers.
 * Leon: I think you always use spi_registers::hardware. You never just say "hardware". So it's not so confusing.
 * Amit: Do we have any consensus here?
 * Johnathan: Not exactly. We all seem to agree to remove Real as the name.
 * Leon: I think the word Registers is too overloaded
 * Pat: Thinking about how we teach this to users, most places you shouldn't be referring to references to the hardware registers anyways. You should be using `spi_registers::Interface` as that lets you swap things out for mocks. `spi_registers::Hardware` is one particular implementation. But you shouldn't be using hardware, you should be passing around things that support the generic interface. So in some ways, not having a registers forces you to recognize that you shouldn't be passing around registers, but rather references to interfaces.
 * Pat: Brad was talking about ergonomics of drivers, and drivers expect registers. But drivers should be using the interface, not registers. Only the instantiation should be using registers. Having Registers makes it too easy to get that wrong
 * Branden: Confused though, as Brad's snippet shows that spi_registers::Real is used in each function
 * Johnathan: That snippet isn't quite right for how this would be used. It wouldn't be in each function like that
 * Pat: A better way to think about that snippet, is that line 12 should only exist once. Not duplicated all over your driver.
 * Johnathan: You should have a generic parameter for what you take in.
 * Pat: So maybe we need to clear up what the interface should look like. Maybe the way is to write up the "how to teach Tock registers" document, and that document can help settle the naming debate.
 * Amit: I agree with that
 * Pat: I'll take a stab at that
 * Pat: We could still re-litigate the internal Register trait. But we can argue that offline. I'm inspired by the argument of avoiding Register term as overloaded.


