# 0006 Implement SBC/ECP now; permission before publishing (supersedes the timing in 0005)

**Context.** Decision 0005 put regional codes after permission from the SBC National Committee and HBRC. The project owner decided (2026-10-16) to implement SBC and ECP during development and obtain permission before Keystone is published or sold.

**Decision.** SBC (2018 and 2024) and ECP (203 2018/2020, 201, 205) modules may be built now. Values and equations come only from official sources (sbc.gov.sa / Saudi Council of Engineers, HBRC / Housing Ministry publications); where an official value is not available, the module refuses with a clear message instead of guessing. Every clause has worked-example tests and a practising engineer's review. **Permission (roadmap R0) is a release blocker**: no public or commercial release containing these modules before it is obtained.

**Consequences.** Regional work proceeds in parallel with Phase 8; release planning must track R0.

*2026-10-16*
