# Tock Core Call Notes 2026-12-09

## Attendees

- Alexandru Radovici
- Amit Levy
- Brad Campbell
- Johnathan Van Why
- Leon Schuermann
- Pat Pannuto

## Updates

- Johnathan: The user who requested the 2.3.1 release announced their work
  (hilshare) on Slack and the Rust Embedded matrix channel. It runs 5 Tock
  boards and lets GitHub actions push apps to them.

## Potentially releasing 2.3.1

- Amit: There was a request for a 2.3.1 release due to a handful of security bug
  fixes. We're in principle set up for this, we have a release branch and can
  backport. We discussed on Matrix and I think we're in favor in general. But
  what do we backport, how, what to block on, who releases, and when do we
  release. So first, do we want to release 2.3.1? We informally reached
  consensus on Matrix but now is the time to object.
- [ Silence ]
- Amit: Do we want to cherrypick to the 2.3 release branch or cut a branch off
  master?
- Johnathan: Our tock-registers dependency is not in a good shape for cutting
  off master.
- Leon: We recently merged a PR documenting that process, so I'm in favor.
- Brad: In favor of keeping this to 2.3.1.
- Amit: Having not done this, is it hard? We have 20-or-so PRs to backport. Is
  that a small cost times N or a big cost times N.
- Leon: I think it's marginal, resolving fairly mechanical conflicts. There's a
  question of how much we want to get assurance that the fixes work. I think
  it's fairly reasonable to spin up a reproducer, run it on Treadmill, then make
  sure it's fixed. I don't think we want to run a full set of release tests.
- Amit: Maybe arguably we care about not introducing additional regressions, but
  anything that made it into 2.3.0 we don't have to catch anything we didn't
  catch.
- Leon: We should just be a bit careful in reasoning about the effects and
  convince ourselves that the changes are localized. That should give us decent
  confidence that we're addressing the issues without breaking things.
- Amit: There's a few open PRs still that could be candidates for making it into
  this release. 5405, 5397 are the top two. They're specifically answers to
  issues raised, so I think those need to be in. There's at least two more that
  are unrelated to their request but could make it in: 5407 and 5388.
- Leon: 5407 seems pretty bad, should backport the fix.
- Amit: Yeah. It's a longstanding bug. There are cases on the nRF52 that you can
  lose alarms or be delayed a long time. I suspect this is related to bugs Tyler
  experienced with OpenThread. So it's bad but it's also something we lived with
  for a long time, and isn't a big deal for existing applications. I think it
  would be good to have it in.
- Leon: This related to a question on Slack. What are the guarantees we want to
  make. This is a liveness bug, that is clearly less devastating than an
  isolation break.
- Johnathan: I'm in favor of including more bug fixes. The risk is that you
  break more than you fix, and that's really unlikely.
- Leon: This is also a fairly high-complexity fix, and we'd want a high degree
  of confidence in not breaking anything else. Compared with the 5388 and 5397,
  the impact is effectively almost zero for real boards, because they only
  affect debug builds or require a board that is already broken. But those fixes
  are trivial. So they're both tricky decisions.
- Amit: To my mind, the latter two seem obviously worth it, because they are
  easy to backport and they win a stronger guarantee. 5407 introduces a loop in
  set_alarm, and you have to reason about the loop terminating quickly. It does,
  but I would've thought it was correct before. It's a timer bug, so it's quite
  difficult to gain confidence from running a few tests, versus experience with
  it.
- Leon: I agree. What is our bar for claiming we are confident in the fix? This
  is similar to a bunch of fixes I wrote for the ESP32, and we're still working
  through unit tests. Should we try to exhaustively list all cases and make sure
  the code works? Do we want to run the full release tests and merge it for half
  a year to find bugs?
- Amit: A counter to the first set is it's introducing new things that might
  have different bugs. In this case, if they have bugs, they're related to
  assumptions about hardware behavior. The core of this bug is that the RTC
  firing a compare event is only guaranteed if you set it at least 2 ticks in
  advance, not just 1.
- Brad: I've looked at the nrf timer bug in detail. To me, the issue is clearly
  identified in the datasheet, the fix outside of assembly is not trivial, and
  the proposed fix in rust is clear. I have no reservations with including it in
  a release as is.
- Leon: It's based on the datasheet, it's based on running experiments on a
  board to verify it matches the datasheet.
- Amit: The previous bug only happened if you hit adding a new alarm in the
  few-microsecond gap where set_alarm overlaps a tick of the underlying counter.
  And there are other circumstances. So I'll be more confident when it's merged
  and used for a while. I've been testing it by running an app for many days.
- Leon: We don't have the Verilog, just hardware.
- Amit: The ESP and nRF52 have different bars. People use the nRF52 and it is
  our flagship. As of 2.3.0, none of the ESP functionality existed.
- Leon: Realistically-speaking it was all broken. This discussion is valuable,
  but hasn't helped move me towards backport or not. Maybe backport and
  brute-force-test. Merging then cutting a patch release a day later needs a
  higher bar.
- Amit: I think we've exhausted the discussion about that, and it's clear that
  5397 and 5405.
- Leon: 5297 is also an issue. It's an actual bug that I need to fix. But no
  boards use it.
- Amit: Who drives the release?
- Leon: I have a process, but want people to tag items that need to be included.
- Amit: So we should go through the agenda items and decide whether to label
  them. What level of testing, how do we test them?
- Amit: One version is to take the reviews and merges on their face as good, and
  maybe doing smoke tests.
- Johnathan: I'm pretty comfortable with that.
- Leon: For the timer one, I would want to run apps that test the subsystem, and
  maybe mock out that system in a unit test.
- Amit: What about all the others? There's a 6LOWPAN one, encryption, RNG
  virtualization, I2C master, lpc55s6x? My point is not to address each one, but
  come up with the strategy.
- Johnathan: Do the testing that makes sense for each PR. That's a lot for the
  timer, but not much for the others.
- Amit: What about ones that have already been merged? There's 23.
- Leon: Now we're suddenly talking about a large number of changes. Historically
  we haven't done patch releases, but releases aren't useful if they're not
  maintained for a while. Our initial discussion was about a narrow set of
  issues that downstream users wanted to list.
- Amit: The agenda item had a long list of already-merged PRs, and a small list
  of not-yet-merged PRs.
- Brad: It feels like we're doing a lot of work without a lot of benefit. Maybe
  do a smaller patch release that makes the users happy?
- Amit: So how much work is backporting a PR? If it's tiny, then we should do a
  lot, but if it's a lot of work then we shouldn't.
- Leon: I want to walk back on something I said earlier. My marginal effort PR
  was informed by the styles and types of bugs we were looking with. This list
  seems substantial. Some of these are major changes to fix systematic issues.
  For those, the effort is significantly harder. Where do we draw the line on
  patch release versus minor release? E.g. the USB fixes have significant diffs
  and there's a lot of discussion on it. My confidence on the fix is effectively
  zero. Small fixes, that affect downstream users, are better.
- Amit: Great. What should be that line? I think the bar for other projects is
  "is there someone willing to backport it".
- Leon: That's not a good bar.
- Amit: We understand that.
- Leon: We should have a high confidence in the fix, it should be narrow and
  small. Especially ones that break isolation, maybe liveness.
- Johnathan: I can draft a list of yes/nos after the meetings. Cannot look at
  PRs and do notes.
- Amit: I created a 2.3.1 backport label that I've applied to 1 PR, which has
  been merged. We'll create a list, then yay or nay them next week.

## tock-register renames

- Johnathan: Decided on Mmio32 rename, did not decide on Real rename last week.
  Need to figure that out and also decide on register_map_mmio32.
- Pat: I put the "how to use and teach tock-registers doc" on my list and
  haven't gotten it done.
- Brad: The more I approve and merged, the more I feel like it's okay. Code not
  yet committed is much easier to change that code that has been committeed.
- Amit: How does that impact the rename question?
- Brad: I can't approve parts of a PR. My mental hangup is I'm either okay with
  the whole PR or not.
- Johnathan: But even if we change things in the tock-registers `main` branch,
  that change won't show up in tock/tock until we can update tock/tock to the
  new main.
- Amit: What direction does that point us in for renaming?
- Pat: What I think it points to is if we're not comfortable merging something
  into Tock because of the name issue, then we should put a brief pause on the
  series of conversion PRs until we resolve the naming issue. That then
  prioritizes the work needed to resolve the naming issue. I am happy to get
  through the work I promised last week and write the "how to teach
  tock-registers" document later today. So I suggest we defer the question of
  Real until later today. Once we resolve that naming, we can resume work on
  Tock migrations. There are a few other decisions: the generated real_ structs,
  which is delayed to. But do we rename register_map_mmio32/register_map_mmio64.
- Johnathan: `register_map_mmio32! {` is just shorthand for `register_map! {
  #![bus(Mmio32)]` so should it be renamed to register_map_mmio32ptr to match
  Mmio32Ptr.
- Pat: register_map_mmio32 created something called Mmio32, right?
- Johnathan: Mmio32 is a struct in tock-registers. register_map_mmio32 is an
  alias for register_map with the Mmio32Ptr bus.
- Amit: This only sounds accessible to people who have already been talking
  about this. So either it's not useful here, or more likely, the rest of us
  need to be brought onboard. Johnathan, what is the impact this could have on
  users?
- Johnathan: The only relevant thing I can think of that isn't the whole
  register_map design is the link to register_map_mmio32's docs?
- Amit: So what would it be renamed to?
- Johnathan: register_map_mmio32ptr?
- Pat: Do we get rid of the alias?
- Brad: Why not have two separate types? They're just conceptually different.
- Johnathan: It's more complex. The only benefit is we get to decide on two
  different names, but then users have to learn the names.
- Amit: When would you use each?
- Johnathan: So you would write register_map of Mmio32, then the code would use
  Mmio32Ptr.
- Amit: Do I ever read Mmio32Ptr?
- Brad: Yes. *shows images previously shared in Matrix*. It shows up when you
  construct a register instance.
- Amit: And what are the options? Mmio32 or Mmio32Ptr?
- Pat: We discussed that extensively on last week's call. And we decided
  Mmio32Ptr. It mirrors the semantics of raw pointers.
- Amit: And the struct taking Mmio32Ptr?
- Brad: We're not discussing that yet.
- Pat: That's a separate topic.
- Amit: So there's another option?
- Brad: Remove register_map_mmio32?
- Amit: If we're considering register_map_mmio32ptr, what's the difference? If
  we decide to change Mmio32 to Mmio32Ptr, why would we not do that for
  register_map?
- Brad: I feel like that conflates things and makes them hard to answer. To me,
  it's not a pointer, it should be the base type like it is now.
- Amit: Does anyone want to change it to register_map_mmio32ptr?
- Brad: The reason it would make sense is if there's no type Mmio32 at all, then
  is that odd it doesn't parallel the underlying type. If you didn't want to use
  the alias, you'd have to change it to Mmio32Ptr.
- Pat: And in the docs, what I don't like is that it currently is the case where
  we have this nice alias. It's 1:1. Now we'll break it, register_map_mmio32
  would expand to register_map_mmio32ptr, because there's no more Mmio32.
- Amit: The Mmio32 that's name here, that's not a type?
- Johnathan: It is a struct.
- Amit: Does it need to be? It's not playing a role? Other than being taken in
  the constructor?
- Johnathan: I guess you can say that.
- Amit: Does it show up in the type?
- Johnathan: The Real type has a generic argument that must be Mmio32.
- Johnathan: I'm having trouble doing notes and keeping up with the
  conversation. But also, shouldn't we have already understood this when we
  approved the register map design?
- Pat: It's top-down versus bottom-up design. From a top-down perspective, does
  the bus want a reference to a Mmio32 address space that is usable, or does it
  want a Mmio32Ptr that it converts a reference? Used versus implemented.
- Johnathan: Yes, I saw a big difference between how register_map was built and
  is used. But existing documented terminology is how it was built.
- Amit: It seems like there's a distinction between the pointer to the thing and
  the thing. In normal Rust, it'd take a pointer.
- Johnathan: Analogous versus othogonal. Not pointer and pointee.
- Pat: Need to leave, will resume thoughts asynchronously.
- Amit: My take. It would be weird to type register_map_mmio32ptr, when I'd
  defining a register map, rather than a pointer to a register map. I understand
  the weird relationship between saying it's an alias, but it's also weird to
  type Mmio32Ptr as the bus. It feels like the thing we're defining is never a
  pointer but what we use is a pointer to the thing we're defining.
- Brad: I really think we're defining both things. We create the pointer, we
  create the thing. We later say this pointer actually points to this thing.
- Amit: I don't know what that means. The thing that implements the Bus trait --
  is that a pointer?
- Johnathan: Yes.
- Amit: Okay. It's weird for a bus to be a pointer.
- Johnathan: I agree, and we could have them be different types.
- Amit: I imagine it would never show up in user code.
- Johnathan: I could prototype that in a tock-registers PR.
- Amit: I'm not necessarily saying you should do that. Having
  register_map_mmio32 define a register map seems natural. Typing
  register_map_mmio32ptr to define a register map seems weird.
- Johnathan: Actually, it might be helpful to draft that PR. It might help us
  separate out the concept of Bus from Address, and communicate better next
  week. So I should do it.
- Johnathan: It sounds like I should prioritize other work than tock-registers
  migration?
- Amit: What about reverting the Mmio32Ptr decision?
- Johnathan: I should draft the split PR. But I do see a circular dependency
  here: I don't want to merge tock-registers PRs until I can see the impact or
  tock/tock, but Brad doesn't want to merge tock/tock PRs until tock-registers
  is changed.
- Brad: There's always a pull to use what there is now. Now is the time to
  figure things out?
- Amit: How does that look different from what's happening?
- Brad: It would be nice to have a way to look at a simple example of code, and
  not have to make it compile, and look like the API we want.
- Amit: You mean what do we want to type out or read?
- Amit: Is this separable from the soundness changes?
- Johnathan: What is the first "this"? A lot of this is tweaks and renames on
  the register_map names, but there's also the separate issue of driver
  construction in tock/tock.
- Amit: Brad is wanting to re-think register_map's design.
- Brad: Yeah, I'm suggesting we re-visit the API. From my limited point of view,
  spending time refactoring other APIs, is I'm proposing cosmetic changes.
  Cosmetic plus some extra stuff that isn't core. It's not changing the core
  model, not changing how registers are accessed or changing bus types.
- Amit: https://github.com/tock/tock-registers/blob/main/examples/rng.rs is that
  what you're looking for as an example of code using it?
- Johnathan: That's the best example I have. The one imprecision is that code
  assumes it runs on real hardware, so the driver constructor is safe.
- Amit: I'm not asking if you agree with the interface, but does it cover it?
- Amit: If we settle register_map, we can mint something that can be ported to
  Tock, then have a new project revisiting register types.
- Brad: That's a PR that's open.
- Amit: And now we're debating things that do have to deal with register_map.
  The RNG example is everything someone would type to use register_map.
- Johnathan: Except the driver's `new` function would be unsafe.
- Amit: So `Rng::new`? Brad, is there anything else that you'd want to change?
- Brad: Yes. I kinda left it out of the last discussion, but this is a change to
  how we create hardware peripheral drivers. We implement RNG, and have never
  had this notion that you could give it different registers. That's a major
  shift. It's not required, we don't have to template this on R. So they're
  shifting multiple things — adding `unsafe`, doing the template thing, and
  changing the register_map API. I was focused in on just the part needed to
  port to the new register_map without the bells and whistles. If we expand it
  to the bells and whistles, now we have this trait called `Interface`, which is
  hard to name. But it's always problematic because anything is called
  Interface.
- Amit: I don't think it's useful to go through a laundry list right now.
- Brad: The issue is the `rng` is completely user-specified. The user could
  write any string, and `register` is particularly hard for me because of name
  collisions. I think that's an issue when we use it. What should the name be?
- Amit: Brad, you suggested writing up what you want people to write. I suggest
  you do that. We can figure it out offline.
- Johnathan: I could also reduce the scope of my migration PR, and remove the
  driver generics or safety comments.
- Amit: That seems orthogonal to whether the API is correct. So that doesn't
  seem helpful. We should see what we want the API to look like.
