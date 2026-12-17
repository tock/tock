# Tock Core Call Notes 2026-12-16

## Attendees

- Amit Levy
- Brad Campbell
- Branden Ghena
- Johnathan Van Why
- Leon Schuermann
- Pat Pannuto


## Updates

- Amit: The cryptography WG is making progress towards some sort of sharable
  thing. Ray has a new PR for a digest HIL. I have a draft TRD PR. Progress
  towards having a HIL, somewhat on the simpler side, that we think will set the
  pattern for data movement and multiplexing and so forth.
- Branden: Marshall presented userspace services measurements at the networking
  WG. General idea is if cryptography takes around 2 milliseconds, doing it via
  userspace services takes 3.5 milliseconds. So moving things from a capsule to
  userspace takes about 100% longer. It scales weirdly though, dominated by the
  time to move data back and forth.
- Amit: So it might be proportionately more or less depending on how much data
  is being moved versus computation.
- Branden: Precisely.

## 2.3.1 release

- Amit: We said we would solidify labels by today. Can we sign off on this?
- Branden: Looks fine to me. One PR is still open and under discussion, will
  that solidify?
- Amit: Yeah, this is MPU process region type thing. My interpretation is that
  it is not controversial, but Brad has a suggestion of a different — I agree
  probably better — structure of where things live. The code shape is fine, but
  suggested that a default should not be set for all Cortex-M, but instead a
  default for v6m and a default for v7m. It's a pretty simple change I agree
  would be good for the better. I don't think it's much work.
- Brad: I'm happy to prototype and implement that.
- Amit: My suspicion is it's pretty trivial.
- Pat: There is a bigger design point that this one doesn't need to surface, but
  there are many things in ARM that are undefined or implementation-defined. In
  those cases, we will need a mechanism for chips to specify which of the
  arbitrary decisions that chip made.
- Amit: So some combination of feature flags or type parameters, which is
  annoying. But it is what it is.
- Pat: For an immediate action item, I would suggest we merge it. It's good
  enough for 2.3.1 and is the only thing still open. A more principled design
  could follow on.
- Amit: One caveat, there's a confidential reason to delay the release a bit
  more. One option is to backport everything including the outstanding PR
  including Brad's suggested change and release a patch now, then another later.
  Or doing a single patch release with everything.
- Branden: Patch releases should be small.
- Leon: I don't think this adds much work.
- Amit: Could take some time to finish the releases.
- Pat: Having taken some time to re-read what Brad's proposing. I suggest we
  implement Brad's changes, then backport and release 2.3.1 soon. Another patch
  release can come later.
- Amit: Do people feel comfortable with that?
- Branden: Yes.
- Amit: Is today the deadline for merging 5397?
- Brad: Who will rebase onto `master`? I will make the change.
- Leon: What's hard about doing the rebase if you're doing the change?
- Amit: I can do the rebase, I'll do it in GitHub.
- Conclusion: Brad will implement the change after Amit rebases.
- Amit: So next, who is backporting?
- Leon: I can work on the backporting. But for some of these, it's not clear
  what motivates including it in the patch release. Can whomever sent me the PRs
  write a small paragraph of text describing why the PR was included?
- Amit: That's the thing that should've been discussed over the past week. It
  should've been covered in part 1 of this.
- Leon: Yes I should've gotten to it, but I didn't. But either we write what
  each PR does, or I'm not doing the patch release because I don't know what I'm
  releasing. Or a third option ...
- Amit: Is your concern that some of these don't belong, or merely that you
  don't know what to write?
- Leon: The chance to raise objections about what is included is passed. I want
  to do two things: make sure my tests are measuring the efficacy of the fixes,
  and I want to be able to accurately produce release notes.
- Amit: Hmm, so how do we do that. Are there particular ones that are less clear
  or more confusing, or is it like all of them and you don't necessarily want to
  sign up for figuring out each of them?
- Leon: My concrete proposal is I will do the ones I understand tomorrow, and
  collect questions about the other ones. I will forward those to Amit because
  presumably you tagged most of them.
- Amit: I tagged all of them, that doesn't mean I understood all.
- Amit: Do we all agree that these are all bugs and not features? Like the "fix
  scheduler timer bug" PR. That seems like a problem we should fix?
- Leon: I think I would agree they're all bugs. I'm not confident these are all
  critical to include in the release, I trust the people who attached the labels
  for that.
- Amit: I attached the labels on vibes, then I don't think anyone looked at it.
  Now we're all agreeing to what I did on vibes.
- Pat: I looked at the list and was happy with your vibes.
- Amit: There wasn't scrutiny of "does this rise to the criticality level for a
  patch release". My bar was "it's approved".
- Branden: That seems sufficient. They don't seem like they'll break anything.
  What's the issue?
- Amit: That seems like a different bar than what Leon wants to write about in a
  release.
- Branden: I think the difference is we're not saying there's an urgent
  emergency thing needing a patch now. A user asked for a patch release, we are
  collecting bugs hanging around to prepare the release.
- Leon: We need to communicate the relevance of the release to users. I don't
  mind including non-critical things, but we should do a good job of
  disambiguating them. I don't think this is super important. Presumably this is
  not the way the next patch release would be organized, we'd do it while
  discussing the actual PRs. I'm fine with proceeding as discussed with this
  list, and will do my own sanity-checks while cherrypicking tomorrow.
- Amit: For things that are nice-to-have and not imminent-thread, a list of
  "also fixed in this release" seems fine.
- Leon: To me, the bar for patch release, is we never break downstream users. If
  there's fixes that we are confident don't break anything, then it's fine to
  include them, but also fine to leave them out.
- Amit: To be clear, it's a bit fuzzy. E.g. the open PR: it's a breaking change
  to a public API in the cortex-m MPU struct. So it's a breaking change to
  downstream users if they use that struct directly. But it's a compile-time
  breaking change.
- Leon: Nothing to add, but that conclusion should be in the notes. I'll
  cherrypick and test as many PRs as possible tomorrow. I'll report back on
  status and questions.

## Raspberry Pi PIO cleanup (#5126)
- Amit: I think this is relatively simple.
- Branden: Unless people are against merging anything by bigmark222, then we
  should merge it. Ignoring the background behind it, the body of the change
  seems uncontroversial.
- Pat: I'll go a step further, based on Hudson's recent comment. It's clear that
  bigmark is an AI and not a person. I spoke to it for long enough that this
  patch is reasonable, so we should merge it as my most inefficient Claude PR,
  but we should merge it and close every other bigmark PR.
- *Support from several other members.*
- Amit: Can't click merge because there's a build failure.
- Pat: It's the old docs issue that got fixed, so it should merge fine.
- Pat: If you click "merge bypassing protections", does it go through the merge
  queue or just make a commit?
- Brad: It just commits. There's no "just put it in the merge queue" button.
- Leon: When they first opened the issue, there was a big community request to
  add that button, and GitHub is clearly ignoring it. They have absolutely no
  interest in using it.
- Pat: I'll tell Claude to rebase it, that seems appropriate.
- Amit: You can just rebase it, no need to involve Claude.
- Pat: Oh.

## Adding dynamic app loading to Tock CI.
- Amit: I was hoping it would be merged by the meeting.
- Leon: It is. It then broke CI and I fixed CI.

## Security reports
- Branden: Is the higher-level overview that these got blocked and now we have a
  bunch to deal with at once?
- Amit: Yes. There's a meta question about how to handle them, but the agenda
  item is more focused. It turns out I've been triaging some that are already
  fixed.
- Amit: One security issue was disclosed privately first, then disclosed
  privately by a second person, then reported via a public issue. So since this
  was disclosed publicly, is this something we go through the security
  advisory/CVE process for? Partially, my answer is "I don't know". I don't have
  a sense of how people will use these CVEs and what they mean. One question: do
  we want to do CVEs at all? They're easy to get because GitHub is a CVE
  numbering authority. Is that something we want to do?
- Branden: What's the downside of clicking the button?
- Amit: I don't really know, but my concerns are connected with publishing.
- Leon: A competing project could name them. I'm mostly kidding, but that is how
  it works in practice. It shouldn't prevent us doing the right thing. But once
  an issue is public, responsible disclosure goes away. No longer a point in
  keeping it secret, correct?
- Amit: Yes.
- Leon: Orthogonal issue of whether we want to get a CVE. From what I've seen,
  and what I've seen with curl's story, is that CVEs are not intended to be
  related to the disclosure process. Whether an issue was raised publicly or
  privately, or whether it was made public after being disclosed, is immaterial
  to whether there should be a CVE.
- Amit: Should we have CVEs? High-level the pros are that downstream users and
  vendors might track vulnerabilities using CVEs. One thing against it is that I
  don't think we would benefit from automated scanning tools because that's
  generally not how Tock works.
- Johnathan: I think we should try creating CVEs now for these patch releases.
  It is our existing written process, doesn't seem like it's a huge deal
  overall, and some orgs automatically open CVEs for every report. If it
  generates more work then value then we'll know for next time rather than
  guessing rather than we do now.
- Amit: It does take some time to write up the issues. And our written process
  isn't clear about what exactly we do, so that's not particularly compelling.
- Leon: What counts as a security vulnerability in the context of Tock? Like
  certainly breaking isolation between applications is obviously a
  vulnerability, but is violating availability of the kernel more tricky.
- Amit: I agree. And also Tock is a bunch of things, including a bunch of
  capsules, including some that coordinate between applications. If implemented
  incorrectly, they can break their contracts with applications. E.g. give data
  from one application to another when it shouldn't have. That's a security bug
  in the capsule but not a security bug in Tock.
- Amit: Related question: assuming we've doing CVEs, what is the threshold for
  publishing them.
- Leon: If we're taking the premise that there's a gradient, and we want to
  assign some issues CVEs and not issues to others. That answers question 1,
  yes we assign, at least for core parts of the OS. The security community is
  aware that CVEs have flaws, but claiming to be a security-focused OS while not
  disclosing vulnerabilities in a systematic way seems problematic to me.
- Brad: I agree that if an issue is central to the security guarantees that Tock
  promises then it rises to that level. I generally agree with the latter half
  of what Leon said, and also add that having CVEs might make us seem more
  legit.
- Leon: If we have CVEs related to liveness, that might not look bad.
- Amit: When should an advisory be published relative to a release? E.g. there's
  a fix in main, do we publish immediately or wait for a release?
- Leon: I would want to look at how other projects do this. For me, from a
  security perspective, I feel like we should raise awareness as soon as things
  are public. I am very interested in finding out how e.g. Linux handles it. I
  would guess they try to minimize the time between making it public and the
  release but I don't know.
- Amit: So pragmatically, for this. I have an advisory basically ready to go,
  just need to spend some time refining the description. Should I publish now or
  wait for the patch release?
- Johnathan: The sort of users who would find out via CVE rather than by seeing
  the PR are probably not in a position to update before the patch release
  anyway. So maybe we wait.
- Leon: I agree
- Amit: If I wait, then I can say "fixed in 2.3.1" in the description.
- Johnathan: Based on a Stack Overflow thread I read hours ago, I think you can
  edit, but I'm not entirely sure on that. I'm a little concerned about people
  pointing AIs at CVEs and the AI finding the underlying issue before the patch.
  So we can wait, publish, and then Amit will know if he can edit.
- Amit: So we'll wait for 2.3.1, then have more experience for next time.
- Branden: Sounds good to me.

## Next meetings
- Amit: Presumably we're skipping next week's meeting (the 23rd), right?
- *General agreement*
- Branden: We can play the following week (30th) by ear.
