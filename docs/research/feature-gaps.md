# Feature gaps against two reference programs (2026-10-18)

**Method.** The owner supplied listings of the programming interfaces of two commercial programs: a US general-purpose analysis and design program, and a European finite-element program with its design add-ons. An interface lists every object, option and result a program exposes, so it is a complete catalogue of *which* features exist. We used the listings only for that. Nothing from them is copied here: no names, identifiers or signatures. Each line below describes a feature in our own words. We then checked each feature against `roadmap.md` and the Keystone crates (grep of `crates/`). Only features that are **missing and not yet planned** are listed. Features the roadmap already plans (buckling, Ritz vectors, nonlinear links and hinges, pushover, cables, tendons, solids, moving loads, staged construction, PSD and steady state, regional codes, slab design, punching, footings, connections, timber, aluminium, cold-formed steel, reports, IFC, Python API and others) are left out.

**Columns.** Size: S = days, M = one to three weeks, L = more than a month. Phase: where the item belongs by the roadmap's phase scopes. Phase 8 items are added as a follow-up block that does **not** reopen the Phase 8 work in progress. ★ = one of the 15 most valuable gaps for a practising building engineer (concrete and steel buildings; Middle East, Eurocode and US codes; prefers RFEM-style workflows).

**Out of scope on purpose.** Both programs have large bridge, offshore and transmission-tower feature sets: bridge modeller, lanes and girder design, bridge rating codes, offshore steel codes, tower codes, sea-state loads. Their design-code lists also cover Chinese, Russian, Korean, Italian, Mexican, New Zealand and other national codes. None of this helps the first tester, so it is not listed. Wave loads remain in Phase 11 as already planned.

## 1. Modelling objects (11)

| # | Feature | Why an engineer wants it | Size | Phase |
|---|---|---|---|---|
| M1 ★ | **Line supports and line hinges on area edges:** supports with stiffness per unit length along a slab or wall edge, and released or partially fixed connections between slab and wall, slab and beam, or two slabs along a shared edge | Slabs resting on walls, pinned slab-to-wall joints and expansion joints are modelled every day. Today an edge can only be supported through its corner joints. | M | 8 |
| M2 | **Two-joint linear spring or link element:** six stiffnesses between two joints, in local axes | Elastomeric bearing pads, flexible connections and soil-structure links in linear analysis, before the nonlinear links of Phase 10 | S | 8 |
| M3 | **Coupled joint spring:** a full 6×6 stiffness matrix at a joint | Foundation impedance from a geotechnical report, pile-group stiffness | S | 8 |
| M4 | **Support stiffness from the column or wall below:** support type computed from the column's or wall's dimensions, height, material and end condition | Floor-by-floor slab models, as the European program offers, without modelling the storey below | S | 8 |
| M5 | **Local mesh refinement:** a finer mesh in a circle or rectangle around a joint, along a line, or in part of an area | Peak moments and punching zones at columns in flat slabs, and wall ends | M | 8 |
| M6 | **Rib members:** a beam under a slab that takes the slab's effective flange into its stiffness and reports T-beam forces | Integrated downstand-beam modelling with the T-section in both analysis and design | M | 8 |
| M7 | **Rigid areas and load-transfer areas:** an area that is infinitely stiff in its plane and out of it, and an area with no stiffness that only passes loads to its edges | Stiff transfer slabs and pile caps; cladding or roof sheeting that carries loads but adds no stiffness | S | 8 |
| M8 | **Additional line and area masses:** mass per length on frames and mass per area on areas, independent of loads | Cladding, partitions and equipment counted as seismic mass without inventing a load pattern | S | 8 |
| M9 | **Expand or shrink areas:** move an area's edges outward or inward by a distance | Slab edges extended to the cladding line, walls trimmed to a core outline | S | 8 |
| M10 | **More templates:** dome, barrel vault, cylindrical tank, stair flight, named truss types (Pratt, Warren, Howe), core and shear-wall building, flat-plate building | Fast start for common non-frame structures (light-mode track U10) | S each | 9 |
| M11 | **Radial extrusion:** a joint extruded to a curved frame, or a frame extruded to a curved wall, about an axis | Silos, tanks and circular cores | S | 9 |

## 2. Properties (10)

| # | Feature | Why an engineer wants it | Size | Phase |
|---|---|---|---|---|
| P1 ★ | **Ribbed, waffle and hollow-block slab properties:** orthotropic plate stiffness from rib geometry (one-way joists with blocks, two-way waffle, hollow-core planks, metal deck), self-weight from the true section | Joist slabs with hollow blocks are the most common floor in the region. Today they need an equivalent solid thickness worked out by hand. | M | 8 |
| P2 | **Orthotropic linear-elastic materials** (E, G and ν per direction) | Needed by P1; also timber panels and CLT later | S | 8 |
| P3 | **Area offsets and variable thickness:** a slab offset from its reference plane (tops level with the beams), thickness varying linearly or by a joint pattern | Correct eccentric slab-beam action, tapered cantilever slabs and haunched walls | M | 8 |
| P4 | **Separate bending thickness in a shell section** (membrane and bending thicknesses given separately) | Metal-deck slabs and corrugated walls, a cheaper alternative to P1 | S | 8 |
| P5 | **Material override per object:** an object uses another material than its section without a new section | Grade changes up a building without duplicating sections | S | 8 |
| P6 | **Mono-symmetric and built-up steel shapes:** unequal-flange I, cover-plated I, double channel, hybrid I with a different web grade, with steel design | Plate girders, crane runway beams and strengthened beams (design refuses asymmetric I today) | M | 12 |
| P7 | **Composite member properties:** concrete-filled tubes and pipes, encased I-sections; composite beam with slab and deck | Prerequisite for composite design (D6) | M | 12 |
| P8 | **Open-web steel joists** as a section type with a load table | US light-industrial roofs | S | 12 |
| P9 | **Material damping:** modal damping and Rayleigh coefficients per material, combined into composite modal damping | Mixed steel and concrete structures, where damping differs by material | S | 10 |
| P10 | **Temperature-dependent material properties** (E and α as functions of temperature) | Fire-situation analysis and thermal loads on industrial plant | S | 11 |

## 3. Loads and automatic loads (15)

| # | Feature | Why an engineer wants it | Size | Phase |
|---|---|---|---|---|
| L1 ★ | **Live load reduction:** ASCE 7-22 4.7 (KLL·AT and the limits) and EN 1991-1-1 6.3.1.2 (αA and αn), per member from the tributary area or storeys carried, shown in the check sheets | Required by US codes and allowed by Eurocode; without it columns and footings are oversized | M | 8 |
| L2 ★ | **Automatic pattern (skip) live loading:** spans or panels loaded alternately and adjacently as EN 1992-1-1 5.1.3 and ACI 318-19 6.4 require, generated as patterns or combination alternatives | Continuous beams and slabs must be designed for the governing arrangement; doing it by hand is slow and error-prone | M | 8 |
| L3 ★ | **Earth and water pressure generator:** at-rest, active and passive soil pressure, surcharge, groundwater table and hydrostatic pressure on basement walls and tank walls, from soil data | Basements and water tanks are routine in the region; today only a joint pattern can do it by hand | M | 8 |
| L4 ★ | **User-coefficient seismic and user storey forces:** equivalent static loads from a given base-shear coefficient and height exponent, or forces typed per storey or diaphragm, with accidental torsion | Lets engineers apply SBC, ECP, UBC 97 or any other code by hand until the official texts are implemented, as one reference program allows | S | 8 |
| L5 | **Accidental eccentricity overridden per diaphragm** in the seismic generator | Irregular floors where one storey needs a different eccentricity | S | 8 |
| L6 | **Acceleration loads:** self-weight applied in X, Y or Z with a factor (vertical seismic as an acceleration, sloshing, transport) | Ev and similar load types without separate patterns | S | 8 |
| L7 | **Range combination:** add only the unfavourable parts of each case (the maximum of the positive values and the minimum of the negative ones) | Envelopes of live-load patterns and moving loads | S | 8 |
| L8 | **Parabolic and tabulated member loads:** a parabolic distribution, and a list of positions and values along the member | Silo and tank pressures on frames, non-linear wind profiles on masts | S | 8 |
| L9 | **Fireproofing weight on steel members** from thickness, density and the section's perimeter, included in self-weight | Accurate dead load in fire-protected steel buildings | S | 8 |
| L10 | **Auto seismic and wind loads for more codes:** ASCE 7-16 (still referenced by some authorities), Indian IS 1893 and IS 875 (widely used by Gulf consultancies), UBC 97 and BS 6399 (legacy Gulf projects), AS/NZS 1170, National Building Code of Canada | Regional reach after SBC and ECP; confirm demand with engineers first | M each | 12 |
| L11 | **Response spectra for the same codes** (IS 1893, ASCE 7-16, UBC 97, NBCC, AS/NZS 1170.4) | Goes with L10 | S each | 12 |
| L12 | **More time functions:** cosine, triangular, sawtooth and user-periodic functions; harmonic loads with frequency and phase | Machine foundations and vibration of floors carrying equipment | S | 10 |
| L13 | **Rotating-machinery load** (centrifugal force from mass, eccentricity and speed) | Pump and fan supports on roofs, common in plant rooms | S | 10 |
| L14 | **Pipe content and internal pressure loads on members** | Pipe racks in industrial projects | S | 11 |
| L15 | **Imposed displacement along a line or a member** | Settlement along a wall footing, a support line that moves | S | 10 |

## 4. Load cases and analysis types (13)

| # | Feature | Why an engineer wants it | Size | Phase |
|---|---|---|---|---|
| A1 ★ | **Accidental torsion in response spectrum cases:** diaphragm eccentricity applied as static torsion combined with the spectrum results (ASCE 7-22 12.9.1.5, EN 1998-1 4.3.3.3.3) | Required whenever a response spectrum analysis replaces the equivalent static method; today only the static generator has it | M | 8 |
| A2 ★ | **Automatic scaling of response spectrum results to the static base shear** (ASCE 7-22 12.9.1.4 forces and drifts, and the matching rules of other codes), with the Cd/Ie displacement factor | Every US-code dynamic analysis needs it; today the dialog tells the user to do it by hand | S | 8 |
| A3 | **Damping in response spectrum cases:** damping per mode, or interpolated by period or frequency | Isolated or mixed structures where modes have different damping | S | 10 |
| A4 | **Signed response spectrum results by the dominant mode** | Design with signed internal forces, as the European program offers, instead of all-positive combined values | M | 10 |
| A5 | **Response spectrum from an accelerogram** (elastic spectrum of a record for chosen damping values) | Checking that records match the target spectrum, site-specific studies | S | 10 |
| A6 | **Floor (in-structure) response spectra** from time history results at chosen joints | Seismic design of equipment and non-structural components (ASCE 7 Chapter 13) | M | 10 |
| A7 | **Several mass sources**, chosen per modal or dynamic case | Different seismic masses for different checks (for example, vibration versus seismic) | S | 10 |
| A8 | **Consistent mass matrix option** (lumped is the only choice today) | Accuracy for coarse meshes and vibration of slabs | S | 10 |
| A9 | **Eigen solver control:** frequency shift, cut-off frequency, convergence tolerance | Finding the modes in a frequency range (floor vibration, machine resonance) | S | 10 |
| A10 | **Multi-support excitation:** a different spectrum or record at each group of supports | Long structures and structures over different soils | L | 11 |
| A11 | **Multi-step linear static cases** (a load pattern stepped through positions or time) | Sequential loading, a quasi-static stepping load | S | 11 |
| A12 | **External results case:** member forces imported from another program or a hand calculation and used in combinations and design | Design members whose forces come from a separate model (sub-models, legacy results) | S | 11 |
| A13 | **Combining results of separate models** in one combination | Building parts analysed separately (podium and tower, stages) | M | 11 |

## 5. Results (8)

| # | Feature | Why an engineer wants it | Size | Phase |
|---|---|---|---|---|
| R1 ★ | **Wall piers and spandrels:** label wall areas as piers or spandrels and report integrated P, V2, V3, T, M2 and M3 along their height or length (integrated results on a member-like line) | Shear walls and cores are designed from integrated forces, and every wall-design workflow starts here | M | 9 |
| R2 ★ | **Averaging of peak moments over column regions:** shell moments and forces averaged in a rectangle or circle (EN 1992-1-1 5.3.2.2(4) moment rounding) | Peak moments at point supports are mesh-dependent; engineers need the design value above the column | M | 9 |
| R3 | **Generalized displacements:** user combinations of joint displacements, such as drift between any two joints or the rotation of a core | Custom drift and serviceability checks | S | 9 |
| R4 | **Base reaction centroids** (where the resultant of FX, FY and FZ acts) and a chosen point for base moments | Checking load placement, foundation eccentricity | S | 9 |
| R5 | **Modal load participation ratios** (static and dynamic) | Shows whether the modes or Ritz vectors capture the applied loads | S | 9 |
| R6 | **Equivalent stresses** (von Mises, Tresca, Rankine) for shells and members, and shell strains | Steel plates, tanks and stress checks | S | 9 |
| R7 | **Assembled joint masses table** | Checking the seismic mass by location | S | 9 |
| R8 | **Shell stresses at top and bottom faces with principal directions**, shown as contours | Plate and tank checks (Keystone shows stress resultants) | S | 9 |

## 6. Design (14)

| # | Feature | Why an engineer wants it | Size | Phase |
|---|---|---|---|---|
| D1 ★ | **Shear wall design** (ACI 318-19 Chapters 11 and 18, EN 1992-1-1 walls and EN 1998-1 ductile walls): pier flexure with axial force, shear, boundary elements, spandrel or coupling-beam design | Cores and shear walls carry the lateral load in most concrete buildings in the region | L | 12 |
| D2 ★ | **Beam-column joint checks:** joint shear (ACI 318-19 18.8, EN 1998-1 5.5.3.3) and strong-column/weak-beam ratios (ACI 318-19 18.7.3.2, EN 1998-1 4.4.2.3) | Mandatory for seismic moment frames; reviewers check them first | M | 12 |
| D3 ★ | **Cracked and long-term deflection of concrete members:** effective stiffness (ACI 318-19 24.2, EN 1992-1-1 7.4.3) with creep and shrinkage multipliers, beams and slabs | The deflection check of concrete beams and slabs that every submission needs | M | 12 |
| D4 ★ | **General concrete sections in design:** L, T, box, cross and Section Designer shapes as columns and walls (biaxial N-M by strain compatibility) | L-shaped wall ends, odd columns and box cores; today only rectangular and circular columns are designed | M | 12 |
| D5 | **Seismic detailing of concrete frames:** ACI 318-19 Chapter 18 (special and intermediate moment frames, capacity-design shear, confinement) and EN 1998-1 ductility classes M and H | Design forces and detailing that seismic codes require for the region's high-seismicity areas | L | 12 |
| D6 ★ | **Composite beam and composite column design** (AISC 360-22 Chapter I, EN 1994-1-1): studs, deck, construction stage, partial interaction, deflection | Steel office floors are composite almost everywhere | L | 12 |
| D7 | **Liquid-retaining structures** (ACI 350 and EN 1992-3): tighter crack and stress limits for tanks and reservoirs | Water tanks are a very common job in the Gulf | M | 12 |
| D8 | **Elastic stress check of steel** for any section (Section Designer shapes) and for steel plates modelled as shells | Shapes and plates the member checks refuse | M | 12 |
| D9 | **Critical moment Mcr from an eigenvalue analysis** of the member, with the load height (top-flange loads destabilising) and end restraints | Lateral-torsional buckling of unusual cases (cantilevers, loads on the top flange) beyond the C1 tables | M | 12 |
| D10 | **Steel optimisation to targets for drift and period**, not only strength | The first research pass found it; engineers size lateral systems for drift | M | 12 |
| D11 | **Older code editions where authorities still reference them:** ACI 318-14 and AISC 360-10 (confirm with engineers before building) | Some Gulf authorities and older projects still reference these editions | M | 12 |
| D12 | **Indian IS 456 and IS 800 design** (many Gulf consultancies use them) | Regional reach; confirm demand | L | 12 |
| D13 | **Concrete members in fire:** EN 1992-1-2 resistance classes R30–R120 (tabulated or zone method) | Fire ratings of beams and columns in submissions | M | 12 |
| D14 | **Reinforcement proposal with curtailment, anchorage and lap lengths** per member and zone (feeds the rebar output track W8) | Turns required areas into bars engineers can draw | M | 12 |

## 7. Tables, interoperability and API (6)

| # | Feature | Why an engineer wants it | Size | Phase |
|---|---|---|---|---|
| T1 | **Project information block:** project, client, engineer, checker and job number, stored in the model and used by reports and tables | Every printed page needs it (part of the calculation package) | S | 9 |
| T2 | **Stable object identifiers** kept through edits, import and export | Round-trip with BIM tools without losing assignments | S | 9 |
| T3 | **User data fields on objects** (key and value pairs that are carried along and exported) | Linking analysis objects to drawings, schedules and BIM parameters | S | 9 |
| T4 | **Plug-in interface:** user extensions added as menu commands, running through the Python API | Firms automate their own checks (the region's engineers already write add-ons for SBC loads) | M | 9 |
| T5 | **Table export to XML** next to CSV and Excel | Tool chains that expect XML | S | 9 |
| T6 | **Architectural IFC model as a background reference** (like the DXF background layers) | Tracing structure from the architect's model | M | 9 |

## 8. UI and workflow (3)

| # | Feature | Why an engineer wants it | Size | Phase |
|---|---|---|---|---|
| U1 | **Select lines parallel to an axis or to a picked line, and select by constraint** | Quick selection of all beams in one direction | S | 9 |
| U2 | **Show the analysis model** (generated joints, mesh, rigid offsets and constraints as the solver sees them) as one display option | Engineers check what the solver actually analyses (the mesh display exists; offsets and generated nodes do not) | S | 9 |
| U3 | **Undeformed geometry updated from a scaled deformed or mode shape** (as a model edit) | Imperfect geometry for stability studies; complements the Phase 10 imperfection cases | S | 10 |

## Counts

| Area | Gaps |
|---|---|
| Modelling objects | 11 |
| Properties | 10 |
| Loads and automatic loads | 15 |
| Load cases and analysis types | 13 |
| Results | 8 |
| Design | 14 |
| Tables, interoperability and API | 6 |
| UI and workflow | 3 |
| **Total** | **80** |

## The 15 most valuable gaps for the first tester

1. A1 Accidental torsion in response spectrum cases (8)
2. A2 Scaling response spectrum results to the static base shear (8)
3. L1 Live load reduction (8)
4. L2 Automatic pattern (skip) live loading (8)
5. L3 Earth and water pressure generator for basements and tanks (8)
6. L4 User-coefficient seismic and user storey forces (8)
7. M1 Line supports and line hinges on area edges (8)
8. P1 Ribbed, waffle and hollow-block slab properties (8)
9. R1 Wall piers and spandrels with integrated forces (9)
10. R2 Averaging of peak moments over column regions (9)
11. D1 Shear wall design (12)
12. D2 Beam-column joint shear and strong-column/weak-beam checks (12)
13. D3 Cracked and long-term deflection of concrete members (12)
14. D4 General concrete sections (L, T, box) in design (12)
15. D6 Composite beam and column design (12)

Why these: they are the checks a reviewer of a concrete or steel building submission in the region asks for first (dynamic analysis per code, seismic frame and wall design, slab deflection), or the modelling of the region's most common floor and wall types. Seven of them are Phase 8-sized load and modelling items that can follow the current batch.
