# Engineer feedback and market research (research notes)

> Collected 2026-10-16 by web research. Descriptions are paraphrased; short quotes only; no personal names. Evidence is thin: Reddit, G2 review text and Eng-Tips threads were blocked to automated fetching, so many findings rest on comparison blogs and search snippets. Confidence labels in each section are binding. Next step: read Reddit/Eng-Tips threads through a real browser and, above all, interview practising engineers.

## SAP2000: what engineers say

**SAP2000 practitioner-sentiment research: report**

**Read this first: the evidence is thin.**
- G2, Capterra, GetApp, SoftwareAdvice and TrustRadius have no usable SAP2000 reviews. Capterra only returned SAP SE's enterprise products. Techjockey is the only review site with SAP2000 entries, and it has 2 reviews, both from January 2020.
- Reddit was not reachable. WebFetch blocks it, and search returned no Reddit threads. Nothing below comes from Reddit.
- Eng-Tips returns HTTP 403 to WebFetch. I only have search-engine snippets of its threads, mostly old ones (2006 to about 2021, plus a few recent). I could not read them in full.
- I found no CSI forum complaints, LinkedIn articles, YouTube comments, or Arabic-language engineer discussions. The Arabic search returned English pages only.
- Most of the "pros and cons" below come from comparison blogs, which are often SEO or vendor-adjacent. I have not counted them as independent practitioner voices, and my "mentions" counts are loose. No claim has more than about 4 sources.
- Items marked "inference" are my reasoning, not findings.

## 1. Top praised aspects
Counts are sources found.

1. **Versatility across structure types.** (5 mentions, medium confidence)
   - Cited as handling nearly any geometry, material or load, from simple frames to bridges, stadiums and industrial plants. Eng-Tips posters add that it has more nonlinear options and some cable support compared with ETABS.
   - Sources: steelcalculator.app; structville.com; structurescentre.com; Eng-Tips thread 122971; alternativeto.net.
2. **Strong analysis and solver breadth.** (5 mentions, medium confidence)
   - Cited: modal, response spectrum, nonlinear static, pushover and time-history, buckling, staged construction, cables.
   - A NIST/NEHRP report found it agreed well with other programs and experiments, except for structures with nonlinear viscous dampers, where it underpredicted displacement.
   - Sources: steelcalculator.app; structville.com; structurescentre.com; techjockey.com review; nehrpsearch.nist.gov/article/PB99-162869/XAB.
3. **Credibility, verification and academic acceptance.** (3 mentions, few sources)
   - Described as "defensible for peer review." CSI publishes verification examples against hand calculations, and one Scribd copy shows less than 1% difference on a column P-M check.
   - Sources: steelcalculator.app; the Scribd copies of CSI's verification examples (e.g. scribd.com/document/256178179/Methodology).
4. **Built-in steel and concrete design with code load combinations.** (2 mentions, few sources)
   - One steel engineer called it a favourite for steel work.
   - Sources: Eng-Tips thread 122971 and thread 159836 (snippets).
5. **API and scripting.** (1 to 2 mentions, few sources)
   - A .NET/Python/MATLAB API is cited for parametric studies.
   - Sources: steelcalculator.app; Eng-Tips OAPI thread (about 2021).
6. **Integration with the wider CSI family** (ETABS, SAFE, CSiBridge). (2 mentions, few sources)
   - Sources: structville.com; Eng-Tips thread 487232 (snippet).
7. **Ease of use for basic work.** (2 mentions, single sources)
   - A 2020 Techjockey reviewer called it "easy to work with." CSI's own marketing says the same, so I discount it.

## 2. Top complaints and pain points

1. **Steep learning curve.** (6 mentions, many sources)
   - Techjockey (2020): complex for beginners, with certain commands hard to find. Structville, structurescentre.com and steelcalculator.app all say the same.
   - steelcalculator.app estimates 40 to 80 hours before a user is productive. This figure is unsourced.
   - Techjockey adds that a user may need some coding.
   - A 2006 Eng-Tips poster said another tool beat SAP2000 "by miles" on ease of use.
2. **Cost.** (5 mentions, many sources, but vague)
   - Techjockey (2020) calls the "higher price" the main drawback.
   - Structville says it is costly for small firms.
   - steelcalculator.app gives roughly $5k to $12k per seat per year.
   - structurescentre.com gives about $8k perpetual or $4k per year.
   - sehatdiri.com lists it as the most expensive option in its table (an estimated $18k perpetual equivalent).
   - All figures are blog estimates and disagree with each other.
3. **BIM and Revit interoperability.** (4 mentions, medium confidence)
   - One Eng-Tips engineer said moving models between analysis software and Revit is messy. You "spend more time cleaning up" than remodelling by hand.
   - A Speckle forum thread reports a Revit to SAP2000 v24 transfer that claimed success but created no elements.
   - Structville says BIM integration is limited and needs add-ons or the API.
   - The IDEA StatiCa limitations page lists friction with SAP2000/ETABS links. After syncing, load-combination types reset and must be reassigned. The SAP2000 24.1.0 patch broke the Checkbot link, and the workaround needs admin rights. Internal-force signs can come out opposite.
4. **Slow display or refresh on large models.** (1 mention, single source)
   - An Eng-Tips user with many load combinations said the 3D view takes "forever" to update after analysis.
5. **Crashes and file loss.** (3 mentions, few sources)
   - Force-quitting corrupted a model file (same Eng-Tips thread as item 4).
   - Version 25.3.0 reportedly terminated every time on Draw Special Joint. CSI could not reproduce it.
   - Exporting joint reactions for many time steps crashed it, even to Excel or Access.
6. **Vague error messages.** (1 mention, single source)
   - On the export crash, a replier called the message "exceedingly vague" and said to check model stability first.
7. **Fixed, awkward unit system.** (1 mention, single source)
   - A 2000s Eng-Tips poster said units are always one of kip/in, kip/ft or lb/ft, unlike RISA, where length and force units are set independently.
8. **Weak or manual design automation.**
   - One blog says steel design is less streamlined than RAM or Tekla (single source).
   - A forum poster said it cannot design general sections without detailed section data (single source).
   - Another said ETABS gives better design output than SAP2000 (single source).
9. **Weak collaboration and cloud features.** (2 mentions, few sources)
   - sehatdiri.com rates it "Limited"; structurescentre.com agrees.
10. **Windows only.** (1 mention, single source: steelcalculator.app)
11. **Overkill for small jobs.** (1 mention, single source: steelcalculator.app)
12. **Model-locking side effects.** (CSI release notes, single source)
    - Release notes mention fixes where toolbar commands on a locked model could trigger an unintended re-run of the analysis.
13. **Licensing change.** (2 mentions, single type of source)
    - Cloud licences are now the default for new purchasers, with legacy standalone or network licences kept separately. University IT pages show departments moving to cloud licences. I found no complaints about the dongle or licence model itself.
14. **Educational version limits.** (CSI wiki)
    - 30 joints for nonlinear problems and 100 for other analyses. This is a fact, not a complaint.

I found no sources for these, so I am not asserting them: report generation quality, slow meshing, no undo after lock, or an "outdated UI." Searches for an "outdated interface" returned nothing.

## 3. Workflow frustrations, step by step
These are thin. Most of this is inference from the findings above, and I mark which items have direct evidence.
- **Modelling:** discovering commands is hard for beginners, and fixed units are awkward (the direct evidence is items 1 and 7 above). Nothing found on meshing.
- **Loads:** nothing direct. Code load-combination generation is praised for buildings (item 4 above).
- **Analysis:** a model lock can trigger an unexpected re-run (CSI release notes). Large combination counts slow the display afterwards. Vague errors make failures hard to diagnose.
- **Design:** manual or semi-automated steel checks, and design of arbitrary sections needs detailed section data.
- **Reporting and export:** large result exports crash. I found no direct evidence about report or Word output quality.
- **Interoperability:** Revit and BIM transfers are messy. Third-party links are brittle across versions. Moving between SAP2000 and ETABS needs a CSI converter with both installed, and only some load types transfer (CSI wiki).

## 4. Features engineers wish SAP2000 had
Nothing explicit turned up. The searches found no wish-list threads. The closest evidence points to these (medium to low confidence):
- Cleaner Revit/BIM round-trip (several sources).
- Better design automation for steel and general sections (single sources).
- Independent length and force unit choice (single source).
- Cloud and collaboration features (two blog sources).
- Documented API coverage. One OAPI thread says pushover hinge assignment syntax was missing from the docs (single source).

## 5. Why engineers stay with SAP2000
- **Capability and trust:** breadth and verified results, and it is seen as defensible in peer review (items 1 to 3 above).
- **Habit and hiring:** a firm-ecosystem argument. In the Eng-Tips thread comparing RFEM6 with ETABS, a poster said new hires are more likely to know ETABS than RFEM, so CSI tools are the familiar default. This is a single source.
- **Alternatives are not clearly better:** RFEM's own learning curve is also described as steep (Quora, blogs). One RFEM user praised Dlubal's tutorials and one-to-one live help. I found nothing proving regulators in any region mandate it.

## 6. Regional notes (Middle East)
Essentially nothing found.
- No Saudi, Egyptian or UAE sources, no Arabic-language discussion, and no regional prices.
- The only piracy-related item is an Addis Ababa University thesis. It compared a licensed SAP2000 v12 with a cracked copy on four models, found small numerical differences, and argued against using pirated software. This is Ethiopia, not the Middle East, and is a single source.
- Spam "repack" pages exist, and I did not cite them.
- A Faradars blog (Persian) exists but I did not extract content from it.
- Recommendation: do not rely on this report for regional strategy. It needs real interviews or surveys, or access to Arabic forums and Facebook and Telegram groups.

## 7. Implications for Keystone
Ranked, with the finding each ties to. Items 5, 6 and 12 to 14 are inference or low-confidence.

1. **Make learning fast.** Use discoverable commands, guided workflows, sample models and in-app help. (The learning curve is the most-repeated complaint: 6 sources.)
2. **Price for small firms and regions with piracy pressure.** Offer a generous free or education tier, a fair cloud licence, and no dongle. (Cost: 5 sources; the piracy thesis.) Check the Middle East pricing and piracy points by direct research first.
3. **Make a Revit and IFC round-trip reliable and quick to clean up.** Show a clear import report of what transferred, and add no silent failures. (BIM: 4 sources, the strongest practical pain point.)
4. **Never lose work.** Autosave and crash recovery, and no corrupt files on force-quit. (Crash and corruption: 3 sources.)
5. **Keep the 3D view responsive with many load combinations.** Use incremental redraw and result caching. (Slow display: single source, so test it in your own benchmarks.)
6. **Write specific, actionable error messages.** Give the cause and a suggested fix, especially for instability and export failures. (Vague errors: single source.)
7. **Match SAP2000's analysis breadth.** That means nonlinear static and dynamic, time-history, buckling, staged construction and cables. Publish verification examples against hand calculations and benchmarks. (Praise items 1 to 3.)
8. **Make results defensible.** Provide traceable calculations and a public verification manual. (Authority and peer-review acceptance; single source on acceptance.)
9. **Build design automation for steel, concrete and general sections.** (Design complaints: single sources.)
10. **Ship a first-class scripting API with full documentation and examples.** (API praise; the OAPI documentation gap.)
11. **Offer flexible units.** Let length, force and so on be set independently. (Units: single source.)
12. **Add collaboration features.** Shared models, versioning and comments. (Weak collaboration: 2 blog sources.)
13. **Support macOS and Linux, or a web viewer, as well as Windows.** (Windows-only: single source. Keystone is Rust and can do this cheaply.)
14. **Design for small jobs as well as complex ones.** Avoid the "overkill for a two-storey frame" trap with a lightweight simple-structure mode. (Single source.)
15. **Provide an interoperability path from SAP2000/ETABS models and a clear migration guide.** (Firms stay for habit and ecosystem familiarity, and the CSI converter is limited.)

## URLs consulted
- https://www.techjockey.com/reviews/csi-sap-2000-v18
- https://structville.com/top-20-structural-analysis-and-design-software
- https://steelcalculator.app/reference/steel-design-software-comparison/
- https://structurescentre.com/top-structural-engineering-software-2025/
- https://www.sehatdiri.com/2026/05/csi-sap2000-ultimate-alternative-software.html
- https://alternativeto.net/software/sap2000
- https://www.ideastatica.com/support-center/known-limitations-for-etabs
- https://speckle.community/t/why-receiving-and-sending-model-dont-work-on-sap2000/12245
- https://www.eng-tips.com/viewthread.cfm?qid=122971 (search snippet only)
- https://www.eng-tips.com/viewthread.cfm?qid=445143 (search snippet only)
- https://eng-tips.com/viewthread.cfm?qid=159836 (search snippet only)
- https://eng-tips.com/threads/sap-2000-vs-sframe.187828 (search snippet only)
- https://www.eng-tips.com/threads/rfem6-vs-etabs.573175/ (search snippet only)
- https://www.eng-tips.com/threads/structural-software-comparison-spreadsheet-input-welcome.487232/ (search snippet only)
- https://www.eng-tips.com/viewthread.cfm?qid=508598 (search snippet only)
- https://www.eng-tips.com/viewthread.cfm?qid=500744 (search snippet only)
- https://web.wiki.csiamerica.com/wiki/x/WIoe (CSI educational version limits)
- https://web.wiki.csiamerica.com/wiki/spaces/kb/pages/2002901 (CSI SAP2000/ETABS converter)
- https://installs.csiamerica.com/software/SAP2000/23/ReadMeSAP2000v2300.pdf
- https://www.seasnet.ucla.edu/?p=632
- https://nehrpsearch.nist.gov/article/PB99-162869/XAB
- https://www.scribd.com/document/256178179/Methodology
- https://etd.aau.edu.et/items/d67b3bf1-e7c1-4e1f-a4cc-66bbbbfc4e95
- https://avestia.com/ICCSTE2023_Proceedings/files/paper/ICCSTE_194.pdf
- https://blog.faradars.org/%d9%86%d8%b1%d9%85-%d8%a7%d9%81%d8%b2%d8%a7%d8%b1-%d8%b3%d9%be-%da%86%db%8c%d8%b3%d8%aa/ (Persian blog; listed but not read)

**Suggested follow-up:** the next step is to get past the blocked sources. Fetch Eng-Tips and Reddit through a browser session (the Chrome tools are available) and read the full threads. Then pull CSI forum threads and Arabic Facebook and Telegram groups. That would replace most of the single-source items above.

## RFEM 6: what engineers say

# Dlubal RFEM 6 / RSTAB 9: what engineers say (research report, 2026-10-16)

## Read this first: the evidence is thin
- **I could not reach most of the sources you named.**
  - Eng-Tips, Capterra, Software Advice and Dlubal's old forum (dlubal.com/forum) returned 403 or timed out on direct fetch.
  - The Eng-Tips content below comes only from search-result summaries, not full threads.
  - Reddit, G2, TrustRadius, bauforum24, Statik-Forum, Middle East communities and the Dlubal wish-list board produced no usable pages. That is a search-coverage gap, not proof nothing exists.
- **Independent voices are few.**
  - The tool's own summary of Capterra and Software Advice says each shows about 4 reviews (5.0/5; value for money 4.3). I could not open either page.
  - SourceForge has 0 reviews.
  - About 3 Eng-Tips threads and about 4 community.dlubal.com threads are the only real practitioner content I found.
- **Most of what is available is vendor-friendly.**
  - Dlubal's customer testimonials, Dlubal staff replies in the forum, and a LinkedIn case study are all biased toward RFEM.
  - The SOFiSTiK forum comments are biased toward a competitor.
- **Every rank and count below is a count of the few sources I found.** Treat the confidence labels as binding. I did not find any broad "RFEM 5 to 6 transition opinion" corpus beyond two forum posts.

## 1. Praised aspects
Ranked by number of independent mentions. V = vendor-hosted or vendor-adjacent.

| # | Aspect | Independent mentions | Sources | Confidence |
|---|---|---|---|---|
| 1 | Complex geometry and special materials (timber, glass, membranes, layered members), described as "the go-to software for analyzing complex geometries" | 2 independent: a Canadian Eng-Tips reply recommends it mainly for mass timber and glass; a comparison article. V testimonials add more. | eng-tips.com/threads/rfem6-vs-etabs.573175/ ; structurescentre.com/top-structural-engineering-software-2025/ ; engineeratlas.com/software/rfem/ | few |
| 2 | Nonlinear analysis, dynamics, and results display (graphics, documentation) | 1 independent (Capterra reviewer); 3+ V testimonials | capterra.co.uk/software/1028440/rfem ; dlubal.com/en/company/references/customer-reviews/000259 ; .../000291 ; .../000200 | few |
| 3 | Support and training | 1 independent (Software Advice aggregate 5.0 on 4 reviews, per the search tool); Dlubal community days praised in a V testimonial | softwareadvice.com/product/503263-RFEM/ ; dlubal.com/de/unternehmen/referenzen/kundenrezensionen/000280 | few |
| 4 | RFEM 6 interface "more intuitive" than RFEM 5; quick to learn the input approach | V only (1 Dlubal testimonial plus a Software Advice summary line) | dlubal.com/en/company/references/customer-reviews/000200 ; softwareadvice.com/product/503263-RFEM/ | single source, biased |
| 5 | Add-on modularity and good value for specific needs | 1 Eng-Tips user: adding the Steel Joints add-on was cheaper than keeping a RISA licence after about 3 years | eng-tips.com/threads/steel-connection-software-risa-rfem-ideastatica.584954/ | single source |
| 6 | Revit link and Steel Joints add-on keeping work in one model | 1 LinkedIn case study (promotional) | de.linkedin.com/in/alikaral | single source, biased |
| 7 | Faster operations in RFEM 6 (adding nodes, line releases) | Dlubal staff claim; one community reply says line releases are much faster | community.dlubal.com/t/rfem-6-file-size-and-performance-vs-rfem-5/2241 ; community.dlubal.com/t/imported-rfem-5-model-misses-surfaces-in-rfem-6/2299 | single source, partly vendor |

## 2. Complaints and pain points

| # | Complaint | Independent mentions | Sources | Confidence |
|---|---|---|---|---|
| 1 | **File size and RAM.** An RFEM 6 sample is about 2.5x its RFEM 5 size. A 50x50 m, 3-storey model reached about 8 GB. Cause: each load combination is stored as a full set of results, even for linear analysis. Dlubal calls it by design (new SQLite format, more results) and rejected saving only selected results. Switching to result combinations avoids the growth. | 1 detailed thread (poster notes RFEM 5 had a smaller version of the same issue) | community.dlubal.com/t/rfem-6-file-size-and-performance-vs-rfem-5/2241 | single source, detailed |
| 2 | **Slow with many load combinations.** A concrete design run (103 members, about 350 combinations) showed "remaining time" stuck for hours. The envelope method cut it to under 2 hours but dropped deflections. Unresolved. | 1 thread | community.dlubal.com/t/calculation-time-with-many-load-combinations/3616 | single source |
| 3 | **Antivirus and corporate IT slowing unpacking and calculation.** Dlubal says a kernel change in 6.12 helps. | same thread as #1 | community.dlubal.com/t/rfem-6-file-size-and-performance-vs-rfem-5/2241 | single source |
| 4 | **Features missing versus RFEM 5.** Dlubal support confirms many RFEM 5 functions are still missing and will be added "step by step". Named gaps: CLT design, glass design, RF-TOWER, "Allow Double Members", and some BIM/Revit integration at launch. | 3 Dlubal support or forum answers (vendor admission) | dlubal.com/en/support-and-learning/support/faq/005101 ; dlubal.com/forum/international-dlubal-forum/3724-allow-double-members-rfem6 ; dlubal.com/forum/international-dlubal-forum/3755-rfem5-or-rfem6 | few; good evidence for early versions, may be fixed now (a 2025 release added prestressing tendons and a user-defined material library, per baulinks.de/webplugin/2025/1289.php4) |
| 5 | **RFEM 5 to 6 migration friction.** RFEM 5 files are converted on import (surfaces went missing in one case, caused by malformed nodes from RFEM 5 line releases). An RFEM 5 user asked whether to wait 1 to 2 years because of reported early bugs. | 2 forum threads | community.dlubal.com/t/imported-rfem-5-model-misses-surfaces-in-rfem-6/2299 ; dlubal.com/forum/international-dlubal-forum/3755-rfem5-or-rfem6 | few |
| 6 | **Result combinations never show their loads** in the graphic view (on Dlubal's wish list). | 1 thread | community.dlubal.com/t/rfem-6-file-size-and-performance-vs-rfem-5/2241 | single source |
| 7 | **Learning curve.** "You got to invest some time to learn all the corners." | 1 Capterra reviewer | capterra.co.uk/software/1028440/rfem | single source |
| 8 | **Import/export problems.** Revit 2026 import/export threads (March 2026); an API regression between RFEM 6.02 and 6.03 in the C# client. | 2 | community.dlubal.com/tag/import/90 ; github.com/dlubal-software/Dlubal_CSharp_Client/discussions/44 | few |
| 9 | **BIM support rated limited** in a comparison article. | 1 | structurescentre.com/top-structural-engineering-software-2025/ | single source |
| 10 | **Value for money** is the lowest-scored category (4.3/5). | 1 aggregate | softwareadvice.com/product/503263-RFEM/ | single source |

I found nothing on meshing complaints, report size, or crashes specifically. Do not assume they are absent.

## 3. RFEM versus SAP2000 / ETABS
Evidence is mostly one Eng-Tips thread plus two articles, so confidence is low.

**RFEM does better:**
- Specialised and unusual structures: timber, glass, membranes, layered members.
- Support and documentation (Capterra and Software Advice reviewers, thin).
- Cheaper entry price than SAP2000/ETABS, per one article, though modules add up.
- A user already holding RFEM 6 found it cheaper than a separate connection tool.

**RFEM does worse or is less used:**
- Market standard. In western Canada ETABS is the norm, especially for seismic work. Sharing a tool with colleagues and reviewers matters, and ETABS's large user community offsets RFEM's support advantage. Generalist firms there typically add RFEM alongside ETABS rather than replace it (Eng-Tips thread, summary only).
- Building workflows: ETABS is seen as stronger for multi-storey buildings and BIM.
- Dynamic and time-history analysis: SAP2000 is praised for it in an article; RFEM's modal and response-spectrum are add-ons (Dlubal docs). I found no user head-to-head on dynamics or seismic results.
- Result differences between RFEM and SAP: one forum user saw about 5% higher internal forces in SAP. Dlubal gave no general answer and pointed to verification examples (community.dlubal.com/t/difference-in-results-rfem-vs-other-software/2638).
- Versus SOFiSTiK (competitor claim, biased): SOFiSTiK says RFEM and SCIA lack a construction-stage manager and good Revit/AutoCAD tools (forum.sofistik.de/t/sofistik-in-comparison-to-robot-rfem-scia-etc/886).

## 4. Feature requests and wishes (all from Dlubal staff replies)
- Show loads for result combinations (on the wish list).
- Save only selected results to shrink files (rejected).
- Export model performance metadata to help diagnose slow runs (asked for, unanswered).
- "Allow Double Members" (promised).
- CLT design, glass design, RF-TOWER, fuller Revit integration (acknowledged gaps).
- Faster concrete design with hundreds of combinations.
The actual wish-list board was not reachable.

## 5. Price and licensing perception
Figures conflict and are low quality:
- Capterra: from $1,990 per user per year.
- SourceForge: from EUR 697.50 for a 1-month rental; purchase, rental and subscription options exist.
- Structures Centre: about $3,000 base plus $500 to $2,000 per module.
- Zoftwarehub: about $4,790 base, modules $1,360 to $2,970.
- Dlubal webshop (via search snippet): annual service contracts of $900 (Basic) and $1,340 (Pro).
- Perception: the "expensive for extensive modular setups" concern is mentioned once, as a general article claim, and value for money scored lowest in one aggregate. The add-on model is described as a way to "keep costs down" for those who need few modules. An RFEM 5 to 6 upgrade carries a fixed base fee plus per-add-on fees (Dlubal FAQ 005091).
- Confidence: few. I found no engineer complaining directly about subscription versus perpetual terms.

Sources: softwareadvice.com/product/503263-RFEM/ ; capterra.com/p/249894/RFEM/ ; sourceforge.net/software/product/RFEM/ ; structurescentre.com/top-structural-engineering-software-2025/ ; zoftwarehub.com/en-ae/products/rfem/pricing ; dlubal.com/en/support-and-learning/support/faq/005091

## 6. Implications for Keystone (ranked)
The ranking is my judgement from thin evidence, and the reasons are inferred from the complaint and praise patterns above. Copy as workflow ideas only; never text or art.

1. **Avoid storing full results per load combination.** Store envelopes and base load case results, and compute combinations on demand (RFEM's "result combination" idea) with a fast cached path. File-size and speed complaints are the best-documented pain point (8 GB models, 2.5x bloat).
2. **Make combination-heavy design scale.** Design checks over hundreds of combinations must show real progress, be cancellable, and never silently stall. Offer envelope and enumeration modes without losing deflection results.
3. **Built-in performance diagnostics.** An exportable, anonymised model-size and timing profile lets users report slowness without sharing the model (a user asked for exactly this and got nothing).
4. **Show loads for every combination type** in the graphic view, including superposition-type combinations.
5. **Ship feature parity before asking users to migrate.** The RFEM 5 to 6 gap (missing modules at launch) fed the "wait a year" reaction. Keystone should state exactly what is and is not supported and import legacy data cleanly.
6. **Import tolerance.** Report malformed nodes and releases with repair suggestions rather than silently dropping surfaces.
7. **Copy RFEM's strengths: timber, glass, layered and membrane modelling, and strong nonlinear analysis** as differentiators against SAP2000/ETABS, which users say are weaker there.
8. **Equal-weight dynamics and seismic.** SAP2000/ETABS are trusted for dynamics. Make modal, response-spectrum and time-history first-class and publish verification examples against known benchmarks (RFEM users ask how to trust differences between programs).
9. **Verification library.** Publish and run in-app worked benchmark comparisons so a 5% difference to another program is explainable. Dlubal's answer was only "no general answer".
10. **Pricing clarity.** Offer a transparent price page with a clear bundle, since module-by-module cost and scattered third-party price estimates were the most-flagged value concern. Avoid add-on creep for core checks.
11. **First-class BIM/Revit and IFC exchange** from day one. Articles rate RFEM's BIM support as limited, and Revit import/export threads recur.
12. **Stable public API and versioning.** A minor release (6.02 to 6.03) broke a client. Pin API versions and publish a changelog.
13. **Short onboarding.** Learning-curve complaints are mild but real. Offer templates, a guided first model, and consistent tool placement rather than corner-by-corner discovery.
14. **Interoperate with the user's existing tools.** Firms add RFEM alongside ETABS rather than replace it, so support importing and exporting common formats (SAP2000/ETABS models, results tables) so Keystone can be added to a workflow rather than replace it.
15. **Make IT-friendly.** Support corporate antivirus constraints (fewer small files, no extract-on-open archive step) given the reported slowdowns.

## URLs used
- https://www.capterra.com.au/software/1028440/rfem (and .co.uk, .ca, .in, .co.il, .co.za, .co.nz variants)
- https://www.capterra.com/p/249894/RFEM/ (403 on fetch)
- https://www.softwareadvice.com/product/503263-RFEM/ (403 on fetch)
- https://sourceforge.net/software/product/RFEM/
- https://www.getapp.com/industries-software/a/rfem/
- https://engineeratlas.com/software/rfem/
- https://structurescentre.com/top-structural-engineering-software-2025/
- https://community.dlubal.com/t/rfem-6-file-size-and-performance-vs-rfem-5/2241
- https://community.dlubal.com/t/calculation-time-with-many-load-combinations/3616
- https://community.dlubal.com/t/imported-rfem-5-model-misses-surfaces-in-rfem-6/2299
- https://community.dlubal.com/t/difference-in-results-rfem-vs-other-software/2638
- https://community.dlubal.com/tag/import/90
- https://www.dlubal.com/forum/international-dlubal-forum/3755-rfem5-or-rfem6
- https://www.dlubal.com/forum/international-dlubal-forum/3724-allow-double-members-rfem6
- https://www.dlubal.com/forum/deutschsprachiges-dlubal-forum/3908-wer-hat-schon-rfem-6-in-verwendung (timed out; title only)
- https://www.dlubal.com/en/support-and-learning/support/faq/005101
- https://dlubal.com/en/support-and-learning/support/faq/005091
- https://www.dlubal.com/en/support-and-learning/support/knowledge-base/002034
- https://www.dlubal.com/en/company/references/customer-reviews/000200, 000259, 000291, 000231 (vendor testimonials)
- https://www.dlubal.com/de/unternehmen/referenzen/kundenrezensionen/000280 (vendor testimonial)
- https://www.baulinks.de/webplugin/2025/1289.php4
- https://github.com/dlubal-software/Dlubal_CSharp_Client/discussions/44
- https://www.eng-tips.com/threads/rfem6-vs-etabs.573175/ (403; search summary only)
- https://www.eng-tips.com/threads/steel-connection-software-risa-rfem-ideastatica.584954/ (search summary only)
- https://www.eng-tips.com/threads/rfem-users.582118/ (403)
- https://forum.sofistik.de/t/sofistik-in-comparison-to-robot-rfem-scia-etc/886
- https://de.linkedin.com/in/alikaral
- https://zoftwarehub.com/en-ae/products/rfem/pricing
- https://www.dlubal.com/en-US/support-and-learning/support/knowledge-base/001686 (seismic docs, search snippet)

## Competitors, Middle East market, Mac/iPad demand

KEYSTONE MARKET RESEARCH: summary of what the web evidence supports (no project files edited)

CAVEAT UP FRONT. The search tool returned mostly listicles, vendor pages and old forum snippets. I could not open Reddit, G2 review text, or Autodesk's roadmap page (HTTP 403). Items marked [BG] are my background knowledge and were not verified in this session. Treat them as hypotheses to check. Confidence labels: many / few / single source / BG.

1. COMPETITORS

ETABS and SAP2000 (CSI)
- Platform: Windows only. Confidence: few. AlternativeTo lists Windows only. CSI's requirements list only Windows 10/11 64-bit, per an unofficial guide. URLs: https://alternativeto.net/software/sap2000 ; https://unanswered.io/guide/run-sap2000-on-mac
- ETABS is described as the usual first choice for concrete and steel buildings. Confidence: few (listicles). URL: https://caddcentre.com/blog/etabs-vs-staadpro-a-beginners-guide-to-structural-design-software/
- Forum split: concrete buildings mostly ETABS, steel commercial RISA/RAM, industrial RISA-3D/STAAD. Confidence: single source (older Eng-Tips). URL: https://www.eng-tips.com/threads/structural-engineering-software-for-high-rise-buildings.295055/post-1607006
- ETABS 23 release notes (Nov 2025) list new codes (ACI 318-25, CSA A23.3, TCVN 5574:2018, Eurocode 2 shells). No Egyptian or Saudi code appeared in that listing. Confidence: single source. URL: https://www.csiamerica.com/products/etabs/enhancements
- Pricing is perpetual-plus-maintenance or subscription. [BG] Typical complaints are a dated UI and weak reporting. [BG] Not verified.

Bentley STAAD.Pro and RAM
- Old Eng-Tips threads call the GUI dated and report bug and support complaints. Confidence: few, 2008-2017 and possibly stale. One poster saw STAAD as niche with little future. URLs: https://eng-tips.com/threads/how-safe-is-staad.357367 ; https://www.eng-tips.com/threads/staad-vs-others.519344/post-8991780
- Bentley licensing is criticised, and RISA is praised for standalone licences. Confidence: single source. URL: https://www.eng-tips.com/threads/risa-3d-alternate.439257/post-8357561 (approximate thread; search result was https://www.eng-tips.com/threads/risa-3d-alternate.439252/post-8357561)
- A listicle scores STAAD 7.3 overall, ease of use 6.9, value 6.8. It praises code breadth and versatility. An Indian listing shows about INR 97,887 per year for the base edition. Confidence: single source, low quality. URLs: https://gitnux.org/best/structural-analysis-software/ ; https://www.techjockey.com/blog/best-structural-design-analysis-software/amp
- STAAD supports many international codes, with a mixed-use, bridge and industrial positioning. Confidence: few. [BG] Windows-only.

Autodesk Robot Structural Analysis
- Strength: BIM link to Revit. The 2026 Revit integration extension still ships, with bidirectional exchange. URL: https://up1.autodesk.com/RVT/2026/Structural_Analysis_Extension_for_Revit_2026_ReleaseNotes.html
- Reviewers cite a steep learning curve and a slow interface. Confidence: few, listicles.
- Future: a long Autodesk forum thread titled "Save Our RSA" shows user worry that Autodesk is focused on Revit and BIM, not standalone analysis. Confidence: few, user speculation. URL: https://forums.autodesk.com/t5/robot-structural-analysis-forum/save-our-rsa/m-p/7906989
- I found no evidence of discontinuation. Robot 2026 exists, and resellers list it. Autodesk's public roadmap post is from 2020 (could not open it). URL: https://www.autodesk.com/blogs/aec/2020/05/21/robot-structural-analysis-roadmap/
- Autodesk shut down the cloud product Structural Analysis for Revit on 30 June 2018, which fuels the fear. URL: https://autodesk.com/support/technical/article/caas/tsarticles/ts/17SRh2HiEBVWCHejRLKlNw.html
- Windows-only. [BG]

Tekla Structural Designer
- G2 reviewers praise ease of use and 3D visualisation for steel and concrete. The main complaint is limited customisation. Some detailing features are still evolving. Confidence: few. URL: https://www.g2.com/products/tekla-structural-designer/reviews

Midas Gen
- Capterra shows 3.0/5 from one review. Confidence: single source, effectively no signal. URL: https://www.capterra.co.uk/software/217276/midas-gen
- [BG] Midas is strong in Korea, Asia and bridges (Civil), and in the Middle East.

SCIA Engineer, SOFiSTiK, CSC
- I found no engineer reviews. [BG] SCIA and SOFiSTiK are Eurocode-centric, strong in Europe, and Windows-only. SOFiSTiK is scripting-heavy (CADINP) and has Revit/BIM links. Treat all of this as unverified.

SkyCiv
- Cloud/browser; AlternativeTo lists Mac, Windows and Linux. G2: 4.6/5 from about 15 reviews, entry plan about $109 per month. Reviewers favour its support. Confidence: single source (G2 comparison). URL: https://www.g2.com/compare/clearcalcs-vs-skyciv-structural-3d
- SkyCiv's own blog says most leading programs lack Mac versions (vendor bias). URL: https://skyciv.com/?p=5070

ClearCalcs
- Cloud, subscription. G2: 4.6/5 from 10 reviews. Pricing $79, $99 and $149 per month for Basic, Pro and Ultimate. Praised for timber and steel beam calculators that auto-fill material properties. Complaint: the FEA module has no meshing option. Confidence: few. URLs: https://www.capterra.com/p/173974/ClearCalcs/ ; https://g2.com/products/clearcalcs/pricing

ProtaStructure (Prota, Turkey)
- Vendor says it supports a wide range of codes and picks them via country templates. The RC table I could see lists ACI 318 (several editions), BS 8110, CP 65 and several Eurocode 2 national annexes. Its FAQ names Turkish, Indonesian, Philippine, Indian, Colombian, Peruvian and Dominican codes. I could not confirm SBC or ECP. The snippets were truncated, so absence is not proof. Confidence: single source (vendor). URLs: https://protasoftware.com/?p=33962 ; https://protasoftware.com/products/protastructure/ ; https://protasoftware.com/wiki/rc-beam-design-protastructure-ec2/
- [BG] Windows, perpetual or subscription, strong in the Middle East/Turkey. Verify the full code list directly with Prota.

Newer entrants
- Stru AI (AI for design, analysis and construction-document review; reported seed round June 2026), Genia (AI agent parsing CAD/BIM), Shenko AI (calculation documentation assistant), and CivilBot (University of Miami research that generates SAP2000 model code). Confidence: few, vendor or press. URLs: https://www.caplight.com/company/stru ; https://news.miami.edu/stories/2026/07/designing-buildings-more-efficiently.html ; https://www.linkedin.com/company/shenko
- Structure magazine argues the next advances will come from cloud-native workflow architecture, not new solvers. Confidence: single source. URL: https://www.structuremag.org/subject-search/software/

2. UNMET NEEDS (evidence strength per item)
- Mac and cross-platform: ETABS and SAP2000 are Windows-only (few sources). Workarounds are remote Windows desktops or compatibility layers. URL: https://unanswered.io/guide/run-sap2000-on-mac
- Cost for small firms and individuals: repeated across listicles (few). Advanced features are locked to higher tiers.
- Learning curve and dated UI: repeated (few).
- Heavy resource use on large models: single listicle. URL: https://gitnux.org/best/structural-design-software/
- Regional-code compliance: strongest evidence is an engineer post warning that choosing BS 8110 in ETABS for an Egyptian project does not give ECP-compliant results (different safety factors and punching-shear perimeter). Confidence: single source. URL: https://www.scribd.com/document/893023821/RC-Structural-Design
- Verification and transparency: an Eng-Tips reply stresses that every program has bugs and the engineer must check results themselves. Confidence: single source. This supports a case for showing the calculation steps.
- Cloud, collaboration and automation (AI-ready workflows): single source (Structure magazine) plus startup activity.
- Report quality, BIM round-trip, scripting/API, tablet use: no direct evidence found in this session. [BG] These are commonly cited. Do not rely on them without primary-source checking.

3. MIDDLE EAST

Dominant tools
- Job listings pair SBC 304 with ETABS, SAFE, SAP2000 and STAAD Pro as required skills. Confidence: single source. URL: https://www.founditgulf.com/job/senior-structural-design-engineer-fateen-egypt-68489925
- Egyptian freelance marketplaces (Mostaql, Khamsat) are full of ETABS/SAFE offers. Confidence: few. URLs: https://mostaql.com/freelancers/skill/etabs ; https://khamsat.com/engineering/structural-design/4272714
- [BG] Prota, Midas and Robot also have a presence in the region. Unverified.

Codes
- SBC 304 is based on ACI 318 but adapted for hot/dry climate, sulfate, chloride and sabkha soils (Scribd summary, secondary). Confidence: single source. URL: https://www.scribd.com/document/466900328/saudi-building-code-for-concrete-structures-part-one-evolution-of-the-code-pdf
- SBC 301 covers loads (2007 edition cited; SBC 301-2024 and SBC 304-2024 appear in engineer profiles). URL: https://www.saso.gov.sa/en/sectors/product-safety/Documents/SBC-INSP-EN.pdf ; https://ye.linkedin.com/in/mohammed-shayif
- SBC training courses with ACI exist, so demand for SBC fluency is real. URL: https://amlak.net.sa/en/69035/
- ECP edition confusion: guides cite ECP 203-2018 and one profile cites ECP 203-2020. Confidence: few. URL: https://eg.linkedin.com/in/amr-atef56
- Whether existing tools offer built-in SBC or ECP design checks: not established. I found no evidence of native ECP in current ETABS. Because ECP differs from BS/ACI in the factors noted above, a verified native ECP 203/205 and SBC module could be a differentiator. This is an inference, so confirm each tool's current code list.

Regulation
- I found no documented rule requiring licensed software in Saudi municipalities or the Egyptian syndicate. Gap. SBC oversight is by SASO with the Saudi Council of Engineers, per a low-reliability mirror PDF.

Piracy
- Saudi software piracy was 51% in 2011 (BSA via IIPA), commercial value about SR 1.7bn; the Middle East was 57% in 2005. Confidence: few. Data is old and not engineering-specific. URLs: https://www.arabnews.com/saudiarabia/software-theft-hits-sr-17-bn ; https://www.iipa.org/files/uploads/2017/12/2014SPEC301SAUDIARABIA.pdf ; https://www.agip.com/News/en/news/993
- Arabic language: the demand is visible in Arabic-language marketplaces and tutorials (Mostaql, Khamsat, Amwaly blog). Nothing documents a need for an Arabic UI or Arabic reports specifically. URL: https://tech.amwaly.com/blog/145817/

4. MAC AND iPAD
- Demand evidence: thin. I found no polls and no Reddit or forum threads (search tool limits). The only demand signals are vendor content such as SkyCiv's Mac-alternatives post and compatibility-layer guides for running SAP2000 on Mac. Existing Mac options are mainly browser-based tools (SkyCiv, ClearCalcs). One SkyCiv-sourced list of native Mac apps says they are limited in analysis power (vendor source). I found no iPad structural analysis apps. Confidence: single source, vendor-biased. URLs: https://skyciv.com/?p=5070 ; https://alternativeto.net/software/ram-structural-system
- Next step: search r/StructuralEngineering directly with a logged-in browser tool to get real thread counts.

5. IMPLICATIONS FOR KEYSTONE (ranked)
1. SBC (301/304/306) and ECP (201/203/205) as first-class, verified design modules. Strongest regional differentiator; evidence that general tools don't give ECP-compliant results. Risk: code editions (SBC-2024, ECP 203-2018 vs 2020) and liability; needs validation against hand calcs.
2. Transparent, step-by-step calculation reports with code clause references. Supports verification culture; low cost relative to competitors.
3. Native Mac, Windows and Linux in one codebase. A clear gap in desktop analysis tools, but real demand is unquantified.
4. Pricing. Undercut CSI and Bentley for small firms; the cloud tools price at about $79-149 per month. Risk: piracy in the region reduces willingness to pay, so consider low-cost tiers and a free education tier.
5. Modern UI and RFEM-style usability. Dated GUIs and steep learning curves are consistently cited as complaints.
6. BIM interchange (IFC plus Revit link). Robot's BIM link is its strength and its future is uncertain, so there is room. Risk: round-trip fidelity is a big engineering effort.
7. Robot-adjacent users (Revit offices) as a migration target. Capture them with a Revit-compatible exchange and analytical-model import, but do not assume Robot is dying.
8. Scripting and API (Python). Unverified need, but common in similar markets; also enables AI-agent workflows.
9. Arabic UI and bilingual reports (RTL). Likely valued in KSA and Egypt but no documented requirement; test with local engineers.
10. iPad companion (review, markup, light analysis). No competitor evidence found, so it is a differentiator, but demand is unproven.
11. Reliability and solver trust: publish benchmark verification suites. Forum reputation damage for bugs is persistent.
12. Competing with AI entrants (Stru AI, Genia): design APIs for AI model generation and calc review.
13. Risk: Prota's regional templates and entrenched ETABS/SAFE skill base in the Gulf and Egypt. Switching cost is training; offer import of CSI models (.e2k/.s2k) if legally and technically feasible.
14. Risk: licensing and regulatory acceptance. No documented software-approval regime found, but municipal and syndicate reviewers may expect familiar report formats from ETABS or STAAD.
15. Risk: breadth. Competitors cover steel, concrete, timber, seismic, dynamics and nonlinear analysis; match the concrete and steel building core first.

COVERAGE NOTE. Unresolved questions that need primary-source follow-up: Prota's full code list for SBC/ECP; CSI/Bentley current SBC/ECP support; Reddit and Eng-Tips demand threads for Mac/iPad; Robot's current roadmap; SCIA, SOFiSTiK, CSC and Midas sentiment; Saudi/Egyptian licensing rules.

URL LIST
https://forums.autodesk.com/t5/robot-structural-analysis-forum/save-our-rsa/m-p/7906989
https://autodesk.com/support/technical/article/caas/tsarticles/ts/17SRh2HiEBVWCHejRLKlNw.html
https://www.autodesk.com/blogs/aec/2020/05/21/robot-structural-analysis-roadmap/
https://up1.autodesk.com/RVT/2026/Structural_Analysis_Extension_for_Revit_2026_ReleaseNotes.html
https://protasoftware.com/?p=33962
https://protasoftware.com/products/protastructure/
https://protasoftware.com/wiki/rc-beam-design-protastructure-ec2/
https://skyciv.com/?p=5070
https://alternativeto.net/software/sap2000
https://alternativeto.net/software/ram-structural-system
https://unanswered.io/guide/run-sap2000-on-mac
https://gitnux.org/best/structural-analysis-software/
https://gitnux.org/best/structural-design-software/
https://www.techjockey.com/blog/best-structural-design-analysis-software/amp
https://caddcentre.com/blog/etabs-vs-staadpro-a-beginners-guide-to-structural-design-software/
https://www.eng-tips.com/threads/structural-engineering-software-for-high-rise-buildings.295055/post-1607006
https://eng-tips.com/threads/how-safe-is-staad.357367
https://www.eng-tips.com/threads/staad-vs-others.519344/post-8991780
https://www.eng-tips.com/threads/risa-3d-alternate.439252/post-8357561
https://www.capterra.com/p/173974/ClearCalcs/
https://g2.com/products/clearcalcs/pricing
https://www.g2.com/compare/clearcalcs-vs-skyciv-structural-3d
https://www.g2.com/products/tekla-structural-designer/reviews
https://www.capterra.co.uk/software/217276/midas-gen
https://www.csiamerica.com/products/etabs/enhancements
https://www.scribd.com/document/893023821/RC-Structural-Design
https://www.scribd.com/document/466900328/saudi-building-code-for-concrete-structures-part-one-evolution-of-the-code-pdf
https://www.saso.gov.sa/en/sectors/product-safety/Documents/SBC-INSP-EN.pdf
https://amlak.net.sa/en/69035/
https://ye.linkedin.com/in/mohammed-shayif
https://eg.linkedin.com/in/amr-atef56
https://www.founditgulf.com/job/senior-structural-design-engineer-fateen-egypt-68489925
https://mostaql.com/freelancers/skill/etabs
https://khamsat.com/engineering/structural-design/4272714
https://tech.amwaly.com/blog/145817/
https://www.arabnews.com/saudiarabia/software-theft-hits-sr-17-bn
https://www.iipa.org/files/uploads/2017/12/2014SPEC301SAUDIARABIA.pdf
https://www.agip.com/News/en/news/993
https://www.caplight.com/company/stru
https://news.miami.edu/stories/2026/07/designing-buildings-more-efficiently.html
https://www.linkedin.com/company/shenko
https://www.structuremag.org/subject-search/software/

## Forum threads read in a real browser (2026-10-16)

Reddit is blocked for the browser tool; Eng-Tips threads were read in full. Paraphrased, no names.

- **RFEM6 vs ETABS** (eng-tips.com/threads/rfem6-vs-etabs.573175, Sep 2025, 13 posts)
  - ETABS is the standard in western Canada, especially for seismic work; using the same tool as reviewers and colleagues matters. RFEM is recommended mainly for mass timber and glass (layered members).
  - **Several engineers use ETABS as an analysis engine only and design elsewhere**: its built-in seismic concrete design is said to handle the Canadian code's detailed requirements poorly; a separate tool is used for shear walls.
  - CSI "basically ignores timber and masonry"; light-frame structures need faked properties.
  - Large firms fight over too few CSI licences; one engineer bought a personal RISA licence to avoid it. Cheap, shareable licences let everyone run analyses.
  - CSI support described as slow and lacking; Dlubal's screen-sharing support and tutorials praised. RFEM's 30 % promotion made ETABS + RISA vs RFEM + add-ons roughly equal in cost.
  - Some doubt that RFEM's steel joints add-on covers the AISC tabulated "standard" connections.
- **Structural software comparison spreadsheet** (…/487232, 19 posts)
  - Small firms look for good value on a perpetual single licence for 1–5 storey commercial work; they weigh ETABS (+ SAFE ~$6k perpetual) against cheaper tools; APIs valued because they enable add-ons.
- **Best foundation design software in 2026** (…/585712, 11 posts)
  - Common workflow: SAP2000 → Excel → SAFE. Engineers value foundation design that takes reactions straight from the superstructure model (SAFE from ETABS/SAP2000, RISA Foundation, RFEM Concrete Foundations); others use hand calculations and spreadsheets.
  - The community reacts badly to disguised vendor marketing: an opening post promoting a product was called out.
- **Effective length from buckling analysis** (…/574057, 10 posts)
  - Effective lengths derived from a global buckling analysis are contested: buckling is a system property; engineers apply judgement or design directly from the buckling load factor.
- **RFEM: "the effective length is not defined"** (…/564517, 20 posts over 3 pages)
  - A beginner's simple model failed because RFEM requires effective lengths to be defined before steel design; replies note most production programs need explicit buckling assumptions. Shows the cost of design errors that don't explain themselves.
- **Finite element analysis on iPad devices** (…/586923, May 2026, no replies)
  - A researcher is prototyping a Swift + Metal general FEM app for Apple Silicon iPads (structural, thermal, meshing, Pencil-based result probing). No structural design codes; no community response, so demand remains unproven.

**Implications added to the roadmap:** sensible default buckling assumptions with clear notes (already K = 1, Lb = L) and errors that explain themselves; effective lengths from buckling shown transparently with override; foundation design linked to superstructure reactions; shareable, affordable licences; timber and masonry as a later differentiator; genuine community engagement instead of disguised marketing; the iPad's edge is design codes and check sheets, not only FEM.

## First tester: floors (2026-10-16)

A practising structural engineer tried the Phase 8 build. He said the floor definition "is not perfect" and that we should look at how RFEM 6 does it, not SAP2000. The plan grid itself was fine. Everything below is paraphrased from the vendors' online manuals (read 2026-10-16). Confidence is high where a manual page was read, and lower where marked.

- **RFEM 6 Building Model** (dlubal.com online manual "Building Model", chapter on stories 005742; KB 001686):
  - A story list with commands to add a story on top, above or below the selected one, or at the bottom, plus a generator that builds stories from existing geometry, and delete.
  - Each story has a top elevation, a bottom (the story below), a height linked to both, and optionally a clear height with slab thickness.
  - A global ground-floor elevation.
  - A "story height modification" setting decides what a height change does: leave the model alone, or move it with the inner nodes kept at their distance from the top, at their distance from the bottom, or proportionally.
  - Drawing works story by story in a 2D top view of the selected stories, and the floor type sets diaphragm behaviour.
  - Not documented: story names, copying stories, similar stories (a KB example built one story and copied it).
- **RFEM 6 building grid** (manual 000221): one object with X/Y/Z line sets.
  - Lines are entered as coordinates with a count × spacing short form, with editable labels.
  - Display options cover lines, labels and dimensions, extensions past the end lines, and labels at either end.
  - Types are Cartesian, inclined, cylindrical and spherical, and grid intersections can be snapped to.
  - The Z set has no story meaning.
- **ETABS** (CSI help: Story Data form, Add/Delete Story, Similar Stories):
  - Quick entry asks for the number of stories, a typical height and a bottom story height.
  - The story table holds name, height (input), elevation (computed), master story, similar to, and splice point/height.
  - The BASE row carries the base elevation, which may be negative for basements.
  - Adding a story either keeps heights (the stories above move up) or keeps elevations (an existing story is split). Either way the new story can be copied from an existing one.
  - Deleting a story either removes its structure (the building gets shorter) or keeps it (only the level goes).
  - A status-bar choice sets whether drawing, selecting and assigning act on one story, on similar stories (the master and those similar to it), or on all stories.
  - Plan views are opened per story.
- **SAP2000**: Z grid lines only, with no stories. With "glue to grid lines" on, joints follow a moved grid line.
- **Revit**: levels have a name, an elevation and a "building story" flag, and show heads in elevation views. Model elements hang off levels.

What Keystone had: storeys as optional objects generated from Z lines, diaphragms or elevations. Changing them never moved the model. The New model window offered only "stories × one storey height", plans were labelled by Z, and nothing let you draw on several floors at once.

What engineers expect, ranked:
1. Quick entry (typical height plus a separate ground and top storey, and basements below a ground level).
2. A storey table with names and heights driving elevations.
3. Height changes that carry the model, with a choice for joints inside the storey.
4. Insert and delete storeys with explicit choices.
5. Plans per storey, and drawing on similar or all storeys.
6. Level names in every view.

All six were built in Phase 8 ("Floors" in the roadmap). Splice points and clear heights remain open.

## First tester: grid (2026-10-16)

After the floors were redone the same engineer's remark "check RFEM, not SAP2000" still applied to the grid. Paraphrased from the vendors' online manuals and API reference (read 2026-10-16).

- **RFEM 6 building grid** (manual 000221, RSTAB 9 003355, API `building_grid`):
  - One object per grid; several grids per model; Active check box.
  - Coordinates per direction as a list with spaces, ascending or descending; "first coordinate, then n × spacing": "4*5000" adds four more lines 5,000 apart. The input line's tooltip explains it.
  - Labels per direction (`labels_list_x/y/z`), filled automatically when coordinates are typed and editable; the numbering scheme is not documented.
  - Origin at a node, typed or picked. Options: lock in graphics, include in "show whole model", show grid points, grid lines, labels, dimensions.
  - Line extensions at the start and end of each direction; labels at the start and/or end per direction.
  - Specific grid: Cartesian, inclined (rotated by angles), cylindrical (points rotated about Z: angles and distances), spherical; orientation by three angles, towards a node, parallel to two nodes or to a line/member system; a user coordinate system as reference.
  - Snapping: the "Building grid" object snap or the CAD toolbar button.
- **RFEM 6 user coordinate systems** (000124): offset XYZ, 3 points, 2 points + angle, point + 3 angles; axes U, V, W; chosen at the bottom of the CAD toolbar; used for node input, loads, clipping, dimensions, guide lines, results.
- **SAP2000 Define Grid System Data** (CSI help):
  - Each grid system is a coordinate system with an origin and orientation relative to the global one (Locate System Origin); Cartesian (X, Y, Z) or cylindrical (R, θ, Z).
  - Spreadsheets per direction: Grid ID (editable), Ordinate or Spacing ("Display grids as"), Line Type (primary/secondary), Visible, Bubble Loc (default End for X and Z, Start for Y), colour; insert and delete rows; Reorder Ordinates; Quick Start (number, spacing, first line).
  - Hide all grid lines; Glue to Grid Lines (joints move with moved lines); bubble size.
- **What engineers expect**, ranked: (1) bays typed as spacings with repeats ("3 × 6 m and 7.5 m"), (2) labels they choose (A, B, C… or 1, 2, 3…, primes like B'), (3) a picture of the grid while typing, (4) moving a grid line moves the structure on it, (5) a rotated wing or a round building on its own grid, with plans and elevations along its lines, (6) dimension strings like on drawings.

**Design decided** (RFEM preferred where they differ): RFEM's "first value, n*spacing" pattern line, with SAP's "Display as Spacing / Ordinates" deciding whether further plain numbers are spacings (default, matches how bays are given) or positions (RFEM's list); SAP's per-line table (label, visible, bubble end) because engineers also want to edit one line; several named grid systems with origin and rotation, Cartesian or cylindrical, which are also the user coordinate systems (SAP: grid systems are coordinate systems; RFEM keeps them separate but uses them the same way); dimension strings per grid (RFEM's option); glue to grid lines (SAP; RFEM glues nodes to guide lines). Inclined and spherical grids, line extensions and lock are left for later.

## Selection, groups and similar floors (2026-10-17)

Checked before building lasso and polygon selection, select in plane by three points, find by number, colour by group, the group brush and similar floors for selecting and assigning.

- **RFEM 6** (online manual "Selection", dlubal.com/en/downloads-and-information/documents/online-manuals/rfem-6/000936): window selection left to right takes enclosed objects, right to left also touched ones; further area shapes rhomboid, ellipse, ring and a freehand lasso ("makes it easier to select objects in an isometric view"; the window-direction rule still applies); Select in Plane: pick the object types, then define the plane by 3 points or a polygonal boundary; Find via Number: object type plus number or a pick from the list, the found object is selected and marked by an arrow that stays while zooming and rotating and disappears with the next click in the workspace.
- **RFEM 6 layers** (Layer Manager images and the RSTAB 9 manual, dlubal.com/en/img/064358, …/rstab-9/006234; Dlubal community thread "Use of layers to manage modelling of complex loads"): CAD-style layers with Current (new objects go there), Visible and Locked columns, layer colours and line types, layer groups; part of the Layout and Drawing (CAD) add-on; loads cannot be put on layers (support suggests visibilities or user-defined views instead).
- **ETABS similar stories** (CSI help, "Similar Stories Drop Down List", docs.csiamerica.com/help-files/etabs/Keyboard_Commands_and_Special_Features/Similar_Stories_Drop_Down_List.htm): One Story / Similar Stories / All Stories in the status bar; with Similar Stories, selecting one object also selects the objects of the same type at the same location on the similar stories and, where appropriate, assignments are made to them; All Stories draws on every level except the base; only active in plan views ("Inactive" in elevations and 3D).
- **SAP2000 / ETABS groups**: the group's display colour is set in Define Groups; View › Set Display Options › "View by colors of: Groups" with a Select button to choose the groups shown in their colours (ETABS help "Set View Options, Select Groups to Show by Color"; the SAP2000 form has the same group choice). Replicate copies the selected assignments (Replicate Options: assignments, loads and design tabs; docs.csiamerica.com/help-files/sap/Menus/Edit/Replicate_Options_Form.htm); group membership is not listed. A CSI wiki note says ETABS does not replicate group assignments and that an option is recognised as needed.

**Decided:** lasso and polygon with the CAD orientation rule (clockwise = window, counter-clockwise = crossing; the box keeps left-to-right / right-to-left), find by label with RFEM's arrow, select in plane through three picked points (the polygon boundary is left open), colour by group with SAP's choice of groups, the group brush, "add copies to the groups of the originals" off by default; similar floors act on selecting and assigning in every window (not only plans, as drawing already did); no separate layers (groups, visibilities and colour by group cover them; locking and a current group are open items). See `architecture.md`, decisions.
