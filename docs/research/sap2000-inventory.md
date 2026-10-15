# SAP2000 capability inventory (research notes)

> Research notes for Keystone planning, collected 2026-10-16 from public documentation. Descriptions are paraphrased in our own words; nothing here is copied product text. Use these notes for *capability coverage* only; Keystone's wording, icons and visuals stay original. Items marked unverified / (S) / (U) must be checked against the source before relying on them.

## Method and legend
- **Base URL H** = `https://docs.csiamerica.com/help-files/sap/`. `[H:Menus/Define/Groups]` means `H` + that path + `.htm`.
- **Pages crawled:** I crawled 633 pages of the public help by following links from known seeds. This gave the real menu page structure. I read the text of about 150 of them, and used the page titles for the rest.
- **Analysis Reference (R):** `https://docs.csiamerica.com/manuals/sap2000/CSiRefer.pdf`. It has 556 pages and the table of contents loaded. `[R:pNN]` is the printed page number. Every Analysis Reference item below was checked against the real table of contents.
- **Release notes (E):** `https://www.csiamerica.com/products/sap2000/enhancements`. I read the v24.0 to v27.1 entries.
- **Compare levels:** `https://www.csiamerica.com/products/sap2000/compare-levels` loaded, but the page text dropped the tier check marks. I can list the feature categories but not which tier has what. Treat tier mapping as [unverified].
- **Descriptions** are in my words. **[unverified]** means the item is not on a page I fetched or read.
- **Dead ends:** `help.csiamerica.com/.../WebHelp/` had no fetchable table of contents. The `docs.csiamerica.com/help-files/sap/` index and `/release-notes/` URLs returned 404. So the crawl cannot show menu order or commands that no crawled page links to. Those are the [unverified] items below.
- **Menu list:** The help's top-level menu folders are File, Edit, View, Define, Draw, Select, Assign, Analyze, Display, Design, Options, Help. **There is no "Tools" menu in the documented set.** Tool-like features live under Options, Edit and Define.

---
## A. MENU-BY-MENU

### A1. File  (H:Menus/File/…)
- New Model: starts a model from a template or blank [File/New_Model]
- Template Blank: empty workspace, also the starting point for imports [Model_Templates/Template_Blank]
- Template Grid Only: quick grid-lines form to start from nothing [Template_Grid_Only]
- Template 2D Frames: portal, concentric brace and eccentric brace frames [Template_2D_Frames]
- Template 2D Trusses: sloped, vertical and Pratt trusses [Template_2D_Trusses]
- Template 3D Frames: open, perimeter, beam-slab and flat-plate buildings [Template_3D_Frames]
- Template 3D Trusses: roof truss, four tower types, guyed tower [Template_3D_Trusses]
- Template Beam: multi-span beam [Template_Beam]
- Template Flat Slab: slab on a division grid [Template_Flat_Slab]
- Template Wall: shear wall with divisions [Template_Wall]
- Template Shells: cylinder, barrel, multi-bay, hyperbolic paraboloid, sphere, domes [Template_Shells]
- Template Solid Models: thick arch, prism, variable arch, block [Template_Solid_Models]
- Template Staircases: one-flight, two-flight and spiral [Template_Staircases]
- Template Storage Structures: water towers and circular silo [Template_Storage_Structures]
- Template Underground Concrete: slabs, risers, 3-sided bridges for subgrade work [Template_Underground_Concrete]
- Template Plates and Pipes: plates, pipes, tubes, pipe supports [Template_Plates_and_Pipes]
- Save / Save As: writes the model; periodic autosave prompt [Save_and_Save_As]
- Modify/Show Project Information: text that flows into reports and tables [Modify-Show_Project_Information]
- Import AutoCAD dxf/dwg: reads CAD geometry [Import/Import_AutoCAD_dxf_dwg_File]
- Import IFC: BIM exchange in [Import_IFC_File]
- Import CIS/2 STEP: steel fabrication exchange [Import_CIS_2_Step_File]
- Import IGES: surface and solid geometry [Import_IGES_File]
- Import NASTRAN .dat [Import_NASTRAN_dat_file]
- Import STAAD / GTSTRUDL [Import_STAAD_GTSTRUDL_std_gti_file]
- Import ProSteel exchange database [Import_ProSteel_Exchange_Database_Import_]
- Import FrameWorks Plus [Import_FrameWorks_Plus_File]
- Import SAP90 text [Import_SAP90_Text_Input_File]
- Import legacy .s2k (V6/V7 and V8–11) [Import_SAP2000_V6_or_V7_s2k_File, Import_SAP2000_V8_to_11_s2k_Text_File]
- Import SAP2000 Access .mdb and Excel .xls [Import_SAP2000_MS_Access_Database_mdb_File, Import_SAP2000_MS_Excel_Spreadsheet_xls_File]
- Import Tabular Database: reads tables in with options and an import log [Import_Tabular_Database_Form, Access_Database_Import_Log_Form]
- Export .s2k text file [Export/Export_SAP2000_s2k_Text_File]
- Export Access .mdb [Export_SAP2000_MS_Access_Database_mdb_file]
- Export Excel .xls [Export_SAP2000_MS_Excel_Spreadsheet_xls_file]
- Print Tables: sends chosen tables to printer, rtf, txt or html [Print_Tables]
- Create Report: generates a report from the report setup [Create_Report]
- Report Setup: contents and format of the report [Report_Setup]
- Advanced Report Writer: custom report builder with cover page, sections, fonts, pictures, page setup, named reports [Advanced_Report_Writer/*]
- Create Video, Cyclic Animation: animates modes or deformed shapes to .avi [Create_Video/Create_Cyclic_Animation_Video]
- Create Video, Multi-Step Animation: animates time-history motion to .avi [Create_Multi_Step_Animation_Video]
- Video compression settings [Video_Compression_Form]
- Batch File Control: runs a list of model files with no user action [Batch_File_Control, Batch_File_Path_Form]
- Show Input/Output Text File: views .s2k, log and function text files [Show_Input-Output_Text_File]
- Add-ons shown on the product page and release notes (not seen as File help pages): DXF export, OBJ import/export (v27), polyface-mesh DXF import (v25.3), Revit/Tekla/BricsCAD links [E, 25.3.0 / 27.0.0]
- [unverified] Open, Close, Exit, recent files, Print Graphics, Capture Picture, Export to CIS/2/IFC/DXF/OBJ. The product page lists the formats but no File help pages for these were reached.

### A2. Edit  (H:Menus/Edit/…)
- Undo/Redo, Cut/Copy/Paste, Delete: [unverified], no page crawled
- Add to Model from Template: merges a template into the current model [Add_to_Model_from_Template]
- Interactive Database Editing: edits model-definition tables in a spreadsheet view [Interactive_Database_Editing, _Form, Import_Log_Form]
- Find and Replace: text search in the table editor [Find_and_Replace]
- Change Labels: rename objects and definitions [Change_Labels]
- Move: shifts selected items by delta X, Y, Z [Move]
- Replicate: copies linearly, radially or by mirror-style plane symmetry, keeping assignments [Replicate, Replicate_Options_Form]
- Extrude: sweeps points to lines, lines to areas, areas to solids, along a path [Extrude]
- Merge Duplicates: combines coincident objects [Merge_Duplicates]
- Show Duplicates: finds coincident objects [referenced from Merge_Duplicates]
- Edit Points, Merge Joints: merge points that are outside auto tolerance [Edit_Points/Merge_Joints]
- Edit Points, Disconnect: splits shared joints [Edit_Points/Disconnect]
- Edit Points, Connect: re-collapses disconnected joints [Edit_Points/Connect]
- Edit Lines, Divide Frames: split by count, length, or at intersections [Edit_Lines/Divide_Frames]
- Edit Lines, Edit Curved Frame Geometry [Edit_Lines/Edit_Curved_Frame_Geometry]
- Edit Lines, Edit Cable Geometry [Edit_Lines/Edit_Cable_Geometry]
- Edit Areas, Divide Areas [Edit_Areas/Divide_Areas]
- Edit Areas, Add Point to Area Edge [Edit_Areas/Add_Point_to_Area_Edge]
- Edit Areas, Remove Points from Area [Edit_Areas/Remove_Points_from_Area]
- Divide Solids: split solids on all faces [Divide_Solids]
- User mesh for areas and solids from DXF (new in v27) [E 27.0.0]
- Solid generation from edge lines (new in v27) [E 27.0.0]
- [unverified] Mirror, Align Points/Lines/Areas, Trim/Extend, Expand/Shrink, Join Lines, Mesh Areas, Reverse Connectivity commands. These probably exist, but I found no Edit-menu pages for them.

### A3. View  (H:Menus/View/…)
- Set 2-D View: plan or elevation plane windows [Set_2-D_View]
- Set 3-D View: arbitrary viewing angle and perspective [Set_3-D_View]
- Set Display Options: toggles object types, labels, sections, extrusion, fill and so on [Set_Display_Options]
- Show Grid [Show_Grid]
- Show Selection Only [Show_Selection_Only]
- Show All [Show_All]
- Remove Selection from View [Remove_Selection_from_View]
- Restore Previous Selection [Restore_Previous_Selection]
- Invert View Selection [View_Invert_View]
- Zoom: five modes on menu and toolbar (in, out, window, previous, full) [Zoom_Feature]
- Previous Zoom [Previous_Zoom]
- [unverified] Pan, Refresh Window, Refresh View, Rubber band zoom naming

### A4. Define  (H:Menus/Define/…)
**Materials**
- Materials: add/edit materials from regional libraries (CSiMaterialLibrary XML) by region, standard, type, grade [Material/Define_Materials]
- Material types: concrete, steel, aluminum, cold-formed, rebar, tendon, other [Material/Define_Materials]
- Material property data, notes, options [Material/Material_Property_Options_Form, Notes_Form]
- Nonlinear material data (stress-strain, hysteresis) [Material/Nonlinear_Material_Data_Form]
- Stress-strain curve plot [Material/Material_Stress_Strain_Curve_Plot_Form]
- Thermal properties [Material/Thermal_Properties_Form]
- Temperature-dependent properties [Material/Temperature_Dependent_Material_Properties]
- Time-dependent concrete/tendon properties (creep, shrinkage, ageing) [Material/Time_Dependent_Properties_for_Concrete_Tendons_Form]
- Time-dependent plot [Material/Material_Property_Time_Dependent_Plot_Form]
- Additional material damping [Material/Additional_Material_Damping_Form]

**Section properties**
- Frame Sections: library shapes, user shapes, imports [Section_Properties/Frame_Sections/Frame_Section]
- Frame section databases (AISC, Euro etc.) [Frame_Sections/Frame_Section_Databases]
- Import frame section property [Frame_Sections/Import_Frame_Section_Property_Form]
- Shape types: I/wide flange, channel, tee, angle, double angle, double channel, box/tube, pipe, circle, rectangular, trapezoidal [Frame_Sections/*_Section]
- Cold-formed C, Z and Hat [Frame_Sections/Cold-Formed_*]
- Built-up I with cover plates [Frame_Sections/Built_Up_I_Section_with_Cover_Plates_]
- Precast I girder, precast U girder [Precast_I_Girder, Precast_U_Girder]
- Joist (user) [Joist_Properties_User]
- General section: direct entry of section properties [General_Section]
- Section Designer section: draw arbitrary composite and reinforced shapes [Section_Designer_Section]
- Non-prismatic sections [Nonprismatic]
- Auto Select List: groups for design optimization [Auto_Select_List]
- Reinforcement data [Reinforcement_Data_Form]
- Property modifiers dialog (stiffness modification factors) [Define/Property_Stiffness_Modification_Factors_Form]
- Area Sections: shell (thin, thick, plate), plane, axisymmetric solid [Area_Sections/Define_Area_Sections, Shell_Section_Data_Form, Plane_Section_Data_Form, Axisymmetric_Solid_Asolid_Section_Data_Form]
- Layered shell definition [Area_Sections/Shell_Section_Layer_Definition_Form]
- Concrete shell design parameters and quick-start [Area_Sections/Concrete_Shell_Section_*]
- Time-dependent shell properties [Area_Sections/Time_Dependent_Properties_Form]
- Cable Sections [Cable_Sections/Cable_Sections, Cable_Section_Data_Form]
- Tendon Sections [Tendon_Sections/*]
- Solid Properties [Solid_Property/*]
- Link/Support Properties: linear and nonlinear link definitions [Link_Support_Properties/*]
- Frequency-dependent link properties [Frequency_Link_Props/*]
- Frame/Cable hinge properties: auto, user and generated [Hinge_Properties/Hinge_Properties]
- Hinge data forms: moment-rotation, deformation-controlled, force-controlled, interacting P-M-M, fiber, interaction surfaces [Hinge_Properties/*]
- Reinforcing bar sizes [Section_Properties/Reinforcement_Bar_Sizes]

**Mass, loads, cases**
- Mass Source: mass from elements, additional masses, load patterns [Define/Mass_Source]
- Load Patterns [Load_Pattern/Define_Load_Patterns]
- Pattern types: Dead, Super Dead, Live, Reduce Live, Quake, Wind, Snow, Other, and more, which drive auto design combos [Load_Pattern/Define_Load_Patterns]
- Auto lateral seismic loads per code [Load_Pattern/Seismic_Loading_Form]
- Auto wind per code (exposure from diaphragm or from frame/area objects) [Load_Pattern/Wind_Load_Pattern_Form]
- Wave loading: wave, current, drag/inertia, marine growth [Load_Pattern/Wave_Load/*]
- Wave+wind pattern [Wave_Wind_Load_Pattern_Form]
- Multi-step moving live load pattern [Multi_Step_Moving_Live_Load_Pattern_Generation_Form]
- Diaphragm eccentricity override [Override_Diaphragm_Eccentricities_Form]
- Load Cases list and editor [Load_Cases/Define_Load_Cases, Load_Case_Data_Form]
- Load Case Tree [Load_Case_Tree_Form]
- Load Combinations: Linear Add, Envelope, Absolute Add, SRSS, Range Add [Load_Combination/Load_Combination]
- Code-generated user combos [Load_Combination/Add_Code_Generated_User_Load_Combinations_Form]

**Functions**
- Response Spectrum functions: user, from file, plus codes (IBC 2003/2006, UBC 94/97, NEHRP 97, BOCA 96, AASHTO 2007, NBCC 95/2005, EC8 2004, NZS 1170.5 2004, NZS 4203, AS 1170.4 2007, Chinese 2002, SP 14.13330 2014) [Functions/Response_Spectrum/*]
- Time-History functions: user, from file, sine, cosine, ramp, triangular, sawtooth, user periodic [Functions/Time_History/*]
- Power Spectral Density functions: user and from file [Functions/Power_Spectral_Density/*]
- Steady-state function [unverified]

**Other Define items**
- Joint Constraints [Joint_Constraints/Define_Joint_Constraints]
- Constraint types: body, diaphragm, plate, rod, beam, equal, local, line, weld [Joint_Constraints/*_Form]
- Symmetry/anti-symmetry constraints: plane, point, axisymmetric, cyclic [Joint_Constraints/Symmetry_and_Anti_Symmetry/*]
- Coordinate/Grid Systems [Coordinate_Grid_System/Define_Coordinate_Systems_Grid]
- Grid editing, quick grid lines, system location/orientation [Coordinate_Grid_System/*]
- Joint Patterns (for spatially varying temperature/pressure) [Define/Joint_Patterns]
- Groups [Define/Groups]
- Section Cuts: integrated forces through a cut [Define/Section_Cuts, Section_Cut_Advanced_Axes_Form]
- Generalized Displacements [Define/Generalized_Displacements]
- Named Sets (for display/tables) [Define/Named_Sets]
- Named Property Sets (shared modifiers and releases) [Define/Named_Property_Sets]
- Pushover Parameter Sets [Define/Pushover_Parameter_Sets]
- Moving Loads: lanes/paths, vehicles, vehicle classes, results saved [Moving_Loads/*]
- Bridge-specific modeler commands: those are CSiBridge, N/A [R:p478]

### A5. Draw  (H:Menus/Draw/…)
- Set Select Mode / Draw Mode switching [Set_Select_Mode, Draw_Mode]
- Reshape Object mode [Set_Reshape_Element_Mode]
- Draw Frame/Cable/Tendon (straight or curved) [Draw_Frame_Cable_Tendon]
- Quick Draw Frame/Cable/Tendon: click-in-grid-cell drawing [Quick_Draw_Frame_Cable_Tendon]
- Quick Draw Braces [Quick_Draw_Braces]
- Quick Draw Secondary Beams [Quick_Draw_Secondary_Beams]
- Draw Poly Area [Draw_Poly_Area]
- Draw Rectangular Area [Draw_Rectangular_Area]
- Quick Draw Area [Quick_Draw_Area]
- Draw 1 Joint Link (grounded spring/support type) [Draw_1_Joint_Link]
- Draw 2 Joint Link [Draw_2_Joint_Link_Element]
- Quick Draw Link [Quick_Draw_Link]
- Draw Special Joint [Draw_Special_Joint]
- Draw Reference Point [Draw_Reference_Point]
- Draw/Edit General Reference Line [Draw_Edit_General_Reference_Line]
- Edit reference line form [Edit_Reference_Line_Form]
- Draw Developed Elevation Definition [Draw_Developed_Elevation_Definition]
- Draw Section Cuts: graphical cuts after analysis [Draw_Section_Cuts]
- Tendon tools: quick-start templates, parabolic layout, move tendon, tendon data and load [Draw/Tendon/*]
- Curved frame and cable geometry dialogs [Draw/Curved_Frames_and_Cables/*]
- Snap To (points, lines, intersections, midpoints, perpendiculars, grid) [Snap_To]
- Drawing controls (keys that lock axes) [Drawing_Controls]
- New Labels: alphanumeric label schemes [New_Labels]
- Floating Properties of Object window: sets section/orientation during drawing [Keyboard_Commands_and_Special_Features/Properties_of_Object_Forms]

### A6. Select  (H:Menus/Select/…)
- Pointer/Window [Select/Select/Pointer_Window]
- Intersecting Line [Select/Select/Intersecting_Line]
- Select All [Select/Select/Select_All]
- Groups [Select/Select/Select_Groups]
- Labels [Select/Select/Select_Labels]
- Coordinate range [Coordinate_Specification/Specified_Coordinate_Range]
- 3D Box [Coordinate_Specification/Select_3D_Box]
- Click joint in XY, XZ or YZ plane [Coordinate_Specification/Select_XY_Plane etc.]
- By property: frame sections, area sections, cable, tendon, solid, link [Select/Select/Properties/*]
- By assignment: joint constraints [Select/Select/Assignments/Select_Joint_Constraints]
- Deselect (same methods, in reverse) [Select/Deselect]
- Get Previous Selection [Select/Get_Previous_Selection]
- Clear Selection [Select/Clear_Selection]
- [unverified] Selection by Assignments: other types such as releases, restraints, loads, hinges. Only joint constraints was crawled. Select Lines/Points/Areas by type [unverified].
- Selection List [Keyboard_Commands_and_Special_Features/Selection_List]

### A7. Assign  (H:Menus/Assign/…)
**Joint**
- Restraints (supports) [Joint/Joint_Restraints]
- Springs [Joint/Joint_Springs]
- Masses [Joint/Joint_Masses]
- Constraints [Joint/Joint_Constraints]
- Panel zones [Joint/Joint_Panel_Zones]
- Local axes [Joint/Joint_Local_Axes]
- Merge numbers [Joint/Merge_Numbers]
- Joint patterns [Assign_Joint_Patterns]

**Frame**
- Frame section [Frame/Frame_Sections]
- Property modifiers [Frame/Frame_Property_Modifiers]
- Releases and partial fixity [Frame/Frame_Releases_and_Partial_Fixity]
- End length offsets with rigid-end factor [Frame/Frame_End_Length_Offsets]
- Local axes [Frame/Frame_Local_Axes]
- Insertion point (cardinal point and joint offsets) [Frame/Frame_Insertion_Point]
- Tension/compression limits [Frame/Frame_Tension_Compression_Limits]
- Hinges [Frame/Hinges/Frame_Hinges]
- Auto hinge assignment [Frame/Hinges/Auto_Hinge_Assignment_Data_Form]
- Automatic frame mesh [Frame/Frame_Automatic_Frame_Mesh]
- Output stations [Frame/Frame_Output_Stations]
- Line mass [Frame/Frame_Line_Mass]
- Line springs [Frame/Frame_Line_Springs]
- P-Delta forces [Frame/Frame_P-Delta_Forces]
- Material temperature [Frame/Frame_Material_Temperature]
- Material property overwrites [Frame/Frame_Material_Property_Overwrites]
- Fireproofing [Frame/Frame_Fireproofing]
- Path (for moving loads) [Frame/Frame_Path]
- Reverse connectivity [Frame/Frame_Reverse_Connectivity]

**Cable and tendon**
- Cable properties, modifiers, insertion point, line mass, output stations, material temperature, overwrites, reverse connectivity [Cable/*]
- Tendon properties, local axes, material temperature, tension/compression limits [Tendon/*]

**Area**
- Section [Area/Area_Sections]
- Stiffness modifiers [Area/Area_Stiffness_Modifiers]
- Thickness overwrites [Area/Area_Thickness_Overwrites]
- Local axes [Area/Area_Local_Axes]
- Springs [Area/Area_Springs]
- Mass [Area/Area_Mass]
- Material temperature and overwrites [Area/Area_Material_Temperature, Area_Material_Property_Overwrites]
- Automatic area mesh [Area/Area_Automatic_Area_Mesh]
- Generate edge constraints [Area/Generate_Edge_Constraints]

**Solid, link**
- Solid properties, local axes, surface spring, switch faces, material temperature, mesh, edge constraints [Solid/*]
- Link properties, local axes, frequency-dependent link properties [Link_Support/*]

**Loads (by object)**
- Joint loads: forces, ground displacements [Joint_Loads/*]
- Frame loads: point, distributed, gravity, temperature, strain, deformation, target force, open-structure wind parameters, auto wave parameters [Fame_Loads/*]
- Cable loads: distributed, gravity, temperature, strain, deformation, target force [Cable_Loads/*]
- Tendon loads: tendon force/stress, gravity, temperature, strain, deformation, target force [Tendon_Loads/*]
- Area loads: uniform, uniform to frame, surface pressure, gravity, temperature, strain, pore pressure, rotate, wind pressure coefficients [Area_Loads/*]
- Solid loads: gravity, surface pressure, pore pressure, strain, temperature [Solid_Loads/*]
- Link loads: gravity [Link_Support_Loads/Assign_Link_Support_Loads_Gravity]

**Other Assign items**
- Assign to Groups [Assign_to_Groups]
- Hysteresis types: elastic, kinematic, degrading, Takeda, pivot, concrete, BRB hardening, isotropic [Assign/*_Hysteresis_Model]
- [unverified] Joint Loads, Temperature; Link Support loads other than gravity; Clear Display of Assigns; Copy Assigns; Update Generated Hinge Properties.

### A8. Analyze  (H:Menus/Analyze/…)
- Set Analysis Options: available DOFs, fast DOF presets (2D/planar presets), auto-save Access/Excel results, solver options [Analyze/Set_Analysis_Options]
- Solver Options: Standard or Advanced solver (Advanced is much faster on large models) [Set_Analysis_Options]
- Output mass and stiffness text files for a chosen case [Set_Analysis_Options]
- Set Load Cases to Run (status, action, delete results, load case tree) [Set_Load_Cases_to_Run_and_Run_Analysis]
- Run Analysis [same page]
- Model Alive: reruns the analysis automatically after every edit [Model_Alive]
- Analysis Window: live log [Analysis_Window]
- Lock Model: automatic after analysis [Options/Locking_and_Unlocking_the_Model]
- [unverified] Automatic Frame Subdivide, Run Static Nonlinear, Show Last Run Log, Merge Joints before analysis

### A9. Display  (H:Menus/Display/…)
- Show Deformed Shape [Show_Deformed_Shape]
- Cyclic animation controls [see File/Create_Video]
- Show Forces/Stresses, Joints (reactions) [Show_Forces_Stresses/Show_Force_Stresses_Joints]
- Show Forces/Stresses, Frames/Cables/Tendons: P, V, T, M diagrams, with optional color contours (v26) [Show_Forces_Stresses_Frames_Cables_Tendons, E 26.0.0]
- Show Forces/Stresses, Shells: force and stress contours [Show_Forces_Stresses_Shells]
- Show Forces/Stresses, Solids [Show_Forces_Stresses_Solids]
- Show Forces/Stresses, Planes [Show_Forces_Stresses_Planes]
- Show Forces/Stresses, Asolids [Show_Forces_Stresses_Asolids]
- Show Forces/Stresses, Links [Show_Force_Stresses_Links]
- Von Mises stress [Von_Mises_Stress]
- Show Load Assigns: joints, frame/cable/tendon, areas, solids, links [Show_Load_Assigns/*]
- Show Misc Assigns: same object types [Show_Miscellaneous_Assigns/*]
- Show Plot Functions: time-history traces [Show_Plot_Function/Plot_Functions]
- Plot function kinds: joint, frame, shell, solid, plane, asolid, link, base reaction, energy, generalized displacement, section cut, time-history load functions [Show_Plot_Function/*]
- Show Influence Lines (moving load) [Show_Influence_Lines]
- Show Response Spectrum Curves (from time histories) [Show_Response_Spectrum_Curves]
- Show Static Pushover Curve: ATC-40 capacity spectrum, FEMA 356 coefficient, FEMA 440 equivalent linearization and displacement modification, base shear vs displacement, kappa factor, SSI [Show_Static_Pushover_Curve/*]
- Step-by-step hinge formation [Step-by-Step_Hinge_Formation]
- Step-by-step pushover forces [Step-by-Step_Pushover_Forces]
- Virtual Work Diagram (member contributions to deflection) [Virtual_Work_Diagram_Form]
- Show Tables: results in tabular form [Show_Tables]
- Save / Show Named Display and Named View [Save_Named_Display, Show_Named_Display, Show_Named_View]
- Show Result Values While Scrolling (Options) [Options/Show_Result_Values_While_Scrolling]
- Information forms by right-click on objects (point, line, area, solid, link) [Keyboard_Commands_and_Special_Features/Information_Forms/*]
- [unverified] Show Mode Shape names, Show Stage Definitions / Story Response

### A10. Design  (H:Menus/Design/…)
- Steel Frame Design: Select Design Groups, Select Design Combos, View/Revise Preferences (code choice), View/Revise Overwrites, Start Design/Check, Interactive Design, Display Design Info, Change Design Section, Verify Analysis vs Design Section, Make Auto Select Null, Set Displacement Targets, Set Time Period Targets [Steel_Frame_Design/SF_*]
- Concrete Frame Design: Select Combos, Preferences, Overwrites, Start Design/Check, Interactive, Display Design Info, Change Section, Verify, Interaction Surface for Section [Concrete_Frame_Design/CF_*]
- Aluminum Frame Design: all of the steel items plus Verify All Members Passed [Aluminum_Frame_Design/Alum_*]
- Cold-Formed Steel Frame Design: similar set (no Display Design Info, no groups) [Cold-Formed_Steel_Frame_Design/CFSF_*]
- Code-generated automatic load combinations [Design/Code-Generated_Automatic_Load_Combinations_for_Type_Code_Form]
- Concrete shell design (rebar demand per area) [Define/…Concrete_Shell_Section_Design_Parameters_Form]
- Steel optimization targets: lateral displacement target and period target, both energy-based [SF_Set_Displacement_Targets, SF_Set_Time_Period_Targets]
- Floor vibration assessment (steel floors, AISC DG11 ch. 7) [E 25.2.0]
- Code additions per release: [E]
  - v24.0: CSA A23.3-19, CSA S16-19
  - v25.0: AS 4100-2020
  - v25.2: API 4F 2020, AISC 360-22/341-22
  - v26.2: EN 1993-1-1:2022
  - v26.0: ACI 350-20
  - v27.0: ACI 318-25, EC2 2023, TCVN 5574:2018, CSA S16-24
  - v27.1: CSA A23.3:2024, KDS 14 31 00:2022
- Aluminum direct analysis method (v26.3); CSA S16 direct analysis method (v27.0) [E]
- Parallelized frame design (v25.1) [E]
- [unverified] Full list of design codes supported. This pass only confirms the codes named in the release notes.
- [unverified] Design menu items for shear wall / slab design

### A11. Options  (H:Menus/Options/…)
- Dimensions/Tolerances: auto-merge tolerance and others [Dimensions_Tolerances]
- Set Program Default Display Units [Set_Program_Default_Display_Units]
- Colors: display and output [Colors]
- 3D View Up Direction (X, Y or Z) [3D_View_Up_Direction]
- Auto Refresh [Auto_Refresh]
- Auto Save Model [Auto_Save_Model]
- Lock/Unlock Model [Locking_and_Unlocking_the_Model]
- Show Floating Property Window [Show_Floating_Property_Window]
- Show Result Values While Scrolling [Show_Result_Values_While_Scrolling]
- Show Tips at Startup [Show_Tips_at_Startup]
- Set Calculator Memory [Set_Calculator_Memory]
- Database submenu: Edit Format File, Set Current Format File Source, Set Table Name Source, Write Default Table Names to XML, Documentation to Word, Auto Regenerate Hinges After Import [Options/Database/*]
- Keyboard/toolbar features: Customize Toolbars, Calculator, Nudge Feature, Right Mouse Button menu [Keyboard_Commands_and_Special_Features/*]
- [unverified] Windows (tile/cascade), Language, Performance options, Model Explorer toggle (explorer introduced v25 [E 25.0.0])

### A12. Help
- Documentation: opens manuals and technical notes tree [Help/Documentation]
- Documentation File Path [Help/Document_File_Path]
- [unverified] About, Search/Contents/Index, Tutorial links
- No Tools menu in the documented set.

---
## B. ANALYSIS REFERENCE TOPICS (R = CSiRefer.pdf, printed pages)

### B1. Objects, coordinates, joints  [R:p7-48]
- Objects vs elements; groups [p7-9]
- Global, local, alternate, cylindrical and spherical coordinate systems [p12-17]
- Joint local axes and the advanced axes (reference vectors) [p24-29]
- Available / restrained / constrained / active / null DOFs [p30-34]
- Support kinds: restraint, spring, nonlinear, distributed (area/line) [p34-38]
- Joint and base reactions [p39]
- Masses; force load; ground displacement load (restraint, spring, link) [p40-45]
- Generalized displacements [p45]
- DOF, mass, displacement, force output [p46-48]

### B2. Constraints and welds  [R:p49-68]
- Body (rigid body) [p51]
- Diaphragm (rigid in-plane floor) [p53]
- Plate [p55]
- Rod [p56]
- Beam [p58]
- Equal (selected DOFs) [p59]
- Local (selected DOFs in joint-local system) [p61]
- Weld: merges joints within tolerance [p65]
- Automatic master joint and stiffness/mass/load transfer [p66]
- Constraint output [p67]
- Line and symmetry constraints (help only) [H:Menus/Define/Joint_Constraints]

### B3. Materials  [R:p69-104]
- Isotropic, uniaxial, orthotropic, anisotropic [p73-75]
- Temperature-dependent properties; element material temperature [p76-77]
- Mass and weight density [p77-78]
- Damping: modal, viscous proportional (mass/stiffness), hysteretic proportional [p78-80]
- Nonlinear behavior: tension/compression, shear, hysteresis, friction and dilatation angles [p80-84]
- Hysteresis models: elastic, kinematic, degrading, Takeda, pivot, concrete, BRB hardening, isotropic [p85-99]
- Modified Darwin-Pecknold concrete model [p100]
- Time-dependent properties, with time-integration control [p101-102]
- Design-type tag [p102]
- New nonlinear solid materials: von Mises plasticity (v27.0), Faria concrete damage plasticity (v27.1) [E]

### B4. Frame element  [R:p105-146]
- Two-joint 3D beam-column with shear deformation [p106]
- Insertion points (cardinal points) [p107, p125]
- Default and advanced local axes [p108-113]
- Section properties: shape types, auto calc, database files, Section Designer, additional mass and weight [p114-120]
- Non-prismatic sections [p120]
- Property modifiers and named property sets [p123-124]
- End offsets, clear length, rigid-end factor [p127-130]
- End releases, partial fixity, unstable release check [p131-132]
- Nonlinear properties: tension/compression limits and plastic hinge [p133-134]
- Mass; self-weight; gravity [p134-135]
- Loads: concentrated span, distributed span (projected options), temperature, strain, deformation, target force [p135-142]
- Internal force output with effect of offsets [p142-144]
- Stress output [p144]
- Coupling of major bending, shear V2 and torsion can be disabled for channel and general sections (v24.0) [E]

### B5. Hinge properties  [R:p147-164]
- Hinge length; plastic deformation curve; scaling [p150-151]
- Strength loss [p152]
- P-M2-M3 hinge types: isotropic, parametric, fiber [p153-156]
- Hysteresis models [p157]
- Automatic, user-defined and generated hinges [p158-160]
- Analysis modeling, computational notes and results [p161-163]
- Layered-shell hinge layer (fiber P-M3) for RC walls (v26.3) [E]
- Option to not save per-fiber results (v25.1) [E]

### B6. Cable element  [R:p165-176]
- Catenary-type element, undeformed length, shape calculator [p167-168]
- Cable vs frame element guidance; segments [p169-170]
- Section and material properties [p171-172]
- Loads: self weight, gravity, distributed, temperature, strain/deformation, target force [p172-174]
- Nonlinear analysis and output [p175]

### B7. Shell element  [R:p177-214]
- Membrane, plate or full shell behavior; homogeneous or layered [p178-179]
- 3 or 4 node geometry; shape guidelines [p180-182]
- Edge constraints for mesh transitions [p183]
- Local axes (normal axis 3, angle, advanced) [p185-189]
- Section types: area, shell, homogeneous, layered [p190-200]
- Property modifiers [p201]
- Joint offsets and thickness overwrites [p203-205]
- Mass; self weight; gravity; uniform load; surface pressure; temperature; strain [p206-210]
- Internal force and stress output [p210]

### B8. Plane, asolid, solid  [R:p215-250]
- Plane element: plane stress / plane strain, incompatible modes [p216-220]
- Asolid: axisymmetric solid, axis of symmetry, arc and thickness, rotate load [p226-235]
- Solid: 8-node brick with degenerate forms, local axes, material angles, incompatible modes [p238-248]
- Loads for these: gravity, surface pressure, pore pressure, temperature [p221-250]
- Stress output [p223, p235, p250]
- Nonlinear solid material behavior (see B3) [E]

### B9. Link/Support element  [R:p251-308]
- One-joint (support) and two-joint (link) objects, zero-length elements [p253]
- Six internal DOFs of deformation; spring and hinge internal model [p260-266]
- Linear uncoupled properties and coupled linear property [p267-270]
- Fixed DOFs [p270]
- Mass; self weight; gravity [p271-272]
- Force and deformation output [p273]
- Nonlinear property types: [p276-304]
  - linear effective stiffness and damping
  - exponential Maxwell damper
  - bilinear Maxwell damper
  - friction-spring damper
  - gap
  - hook
  - Wen plasticity
  - multi-linear elastic
  - multi-linear plastic
  - hysteretic (rubber) isolator
  - friction-pendulum isolator
  - double-acting friction pendulum
  - triple pendulum
- Nonlinear deformation loads [p304]
- Frequency-dependent link properties [p306]
- Sumitomo viscoelastic damper (v26.0), fixed-length viscous dampers (v24.1) [E]
- Link behavior in large displacements (P-Delta plus large displacement) (v26.2) [E]

### B10. Tendon  [R:p309-320]
- Geometry and discretization [p310-311]
- Modeled as load vs modeled as element [p311]
- Local axes (baseline and natural) [p313]
- Section and material; tension/compression limits [p314-315]
- Prestress load [p316]
- Self weight; gravity; temperature; strain; deformation; target force [p317-319]
- Internal force output [p320]

### B11. Load patterns  [R:p321-340]
- Pattern / case / combo relationship [p323]
- Load kinds: force, ground displacement, self weight, gravity, concentrated span, distributed span, tendon prestress, uniform, surface pressure, pore pressure, temperature, strain, deformation, target force, rotate [p325-332]
- Joint patterns [p332]
- Mass source: from elements, from loads, negative mass, multiple sources [p334-336]
- Automated lateral loads [p338]
- Acceleration loads [p338]
- Auto wind and seismic code lists live in the help, not as a single list in the manual [H:Menus/Define/Load_Pattern/*]. Added codes: ASCE 7-22 and NBCC 2020 (v25.0), AS/NZS 1170.2:2021 wind (v27.1) [E]
- [unverified] Full list of supported auto lateral codes

### B12. Load cases and analysis types  [R:p341-364]
- Linear static [p347]
- Multi-step static (moving load, wave) [p348]
- Linear buckling [p349]
- Modal: eigenvector or Ritz vector [p365]
- Response spectrum [p383]
- Linear time history: modal or direct integration [p397]
- Nonlinear static: load or displacement control, pushover, staged construction [p425]
- Nonlinear time history: modal (FNA) or direct integration [p447]
- Steady state [p465]
- Power spectral density [p473]
- Moving load [p477]
- Hyperstatic case type (help) [H:Menus/Define/Load_Cases/Hyperstatic_Form]
- Sequence of analysis; running cases; linear vs nonlinear cases [p344-346]
- Functions [p350]
- Combos: Linear Add, Envelope, Absolute Add, SRSS, Range Add; contributing cases; correspondence [p351-357]
- Global energy response [p357]
- Case options in help: initial conditions, stiffness to use, damping, solution control, additional frequencies [H:Menus/Define/Load_Cases/*]

### B13. Modal  [R:p365-382]
- Eigenvector: number of modes, frequency range, automatic shifting, convergence tolerance, static-correction modes [p366-371]
- Ritz vector: number of modes, starting load vectors, generation cycles [p372-375]
- Output: periods, participation factors, participating mass ratios, load participation ratios [p375-378]

### B14. Response spectrum  [R:p383-396]
- Local axes for the spectrum; function and damping [p385-386]
- Modal combination: CQC, GMC, SRSS, absolute sum, NRC 10-percent, NRC double-sum [p388-391]
- Directional combination: SRSS, CQC3, absolute sum [p391-393]
- Output: modal amplitudes, base reactions [p394]

### B15. Time history  [R:p397-408]
- Spatial load vectors and time functions [p398-400]
- Initial conditions; time steps [p402]
- Modal time history with modal damping [p403]
- Direct integration time history with integration parameters and damping [p405-406]

### B16. Geometric nonlinearity  [R:p409-424]
- Options: none, P-Delta, P-Delta plus large displacements [p411]
- P-Delta in frames and links [p415-418]
- Initial P-Delta analysis (buildings, cables, guyed towers) [p419-422]
- Large displacements; initial large-displacement analysis [p422-423]

### B17. Nonlinear static  [R:p425-446]
- Load control and displacement control [p428-429]
- Initial conditions [p430]
- Output steps; multiple steps saved [p431]
- Solution control: max total steps, max null steps, event-to-event stepping, nonlinear iteration, line search [p433-436]
- Static pushover [p437]
- Staged construction: stages, operations, changing section properties [p439-442]
- Target-force iteration [p444]
- Event lumping tolerance [H:Menus/Define/Load_Cases/Static/Nonlinear/Event_Lumping_Tolerance]

### B18. Nonlinear time history  [R:p447-464]
- Nonlinear modal (FNA): link nonlinearity only, effective stiffness, mode superposition, iterative solution, static period [p451-457]
- Nonlinear direct integration: integration parameters, damping, solution control [p458-461]

### B19. Frequency domain  [R:p465-476]
- Harmonic motion; frequency steps [p466, p471]
- Steady-state analysis [p471]
- Power-spectral-density analysis [p473]

### B20. Moving loads  [R:p477-526]
- Lanes: centerline, eccentricity, width, edges, discretization [p482-484]
- Influence lines and surfaces [p485]
- Vehicle live loads, general vehicle, standard vehicles (AASHTO, Caltrans, Eurocode examples) [p487-518]
- Vehicle classes [p508]
- Moving load cases and response control [p509, p519-521]
- Step-by-step analysis [p521-524]

### B21. Solver, performance, environment  [R:p357-363]
- Solver choice: Standard or Advanced (TAUCS-derived) [H:Menus/Analyze/Set_Analysis_Options]
- Multi-threading and file-size environment variables SAPFIRE_NUM_THREADS, SAPFIRE_FILESIZE_MB [R:p362-363]
- Access to assembled stiffness and mass matrices [R:p363]
- Performance work: many-pattern frame models faster (v23.2); AVX2 consistency (v23.2); faster result recovery (v25.1) [E]
- API: .NET 8 (v26.0), Python/IronPython docs (v24.2) [E]
- Cloud sign-in and offline licensing (v25.1, v26.3), not applicable to Keystone [E]

---
## C. Release-note feature adds worth tracking (v24–v27.1)
- v24.0: time-dependent concrete for AS 3600-2018; euro shell design improvements [E]
- v24.1: viscous dampers fixed-length option; new Indian steel library; crack-width checks in Eurocode 2 [E]
- v25.0: Model Explorer tree; frame hinge assignment presets (distributed plasticity) [E]
- v25.1: functions editable after analysis with a locked model [E]
- v26.0: color contours on frame diagrams [E]
- v26.2: floor vibration database tables [E]
- v27.0: user mesh, OBJ import/export, nonlinear (von Mises) solids [E]
- v27.1: concrete damage-plasticity (Faria) solid model [E]

---
## D. Top 30 for everyday practice
1. Grid and coordinate systems, with templates [Define/Coordinate_Grid_System, File/Model_Templates]
2. Materials from regional libraries [Define/Material]
3. Frame sections: library, Section Designer, general, non-prismatic [Define/Section_Properties/Frame_Sections]
4. Shell/area sections: thin, thick, layered [Define/Section_Properties/Area_Sections]
5. Draw frame, quick draw, area tools [Draw]
6. Restraints, springs, joint constraints (diaphragm, body, equal) [Assign/Joint]
7. Frame releases, offsets, property modifiers [Assign/Frame]
8. Automatic area and frame mesh with edge constraints [Assign/Area, Assign/Frame]
9. Load patterns: dead, live, wind, quake, self weight multiplier [Define/Load_Pattern]
10. Joint, frame distributed and point, area uniform and wind-pressure loads [Assign/*_Loads]
11. Auto seismic and wind lateral loads per code [Define/Load_Pattern]
12. Mass source [Define/Mass_Source]
13. Load cases: linear static, modal, response spectrum, time history, buckling [Define/Load_Cases]
14. Response-spectrum functions per code [Define/Functions/Response_Spectrum]
15. Load combinations, all five types, plus code-generated [Define/Load_Combination]
16. P-Delta and large-displacement options [R:p409-424]
17. Nonlinear static, pushover and staged construction [R:p425-446]
18. Hinges: auto, user-defined, fiber [Define/Section_Properties/Hinge_Properties]
19. Link/support types: isolators, dampers, gap, hook, multilinear [R:p275-308]
20. Cable and tendon elements, with target-force loading [R:p165, p309]
21. Solid element, with nonlinear materials [R:p237; E v27]
22. Section cuts [Define/Section_Cuts]
23. Run analysis and case management, with Model Alive [Analyze]
24. Standard vs Advanced solver [Analyze/Set_Analysis_Options]
25. Show deformed shape, forces and stresses, reactions [Display]
26. Tables display and interactive database editing [Display/Show_Tables, Edit/Interactive_Database_Editing]
27. Pushover curves per ATC-40 and FEMA 440 [Display/Show_Static_Pushover_Curve]
28. Steel and concrete frame design, with interactive redesign [Design]
29. Groups and selection by group, section and coordinate [Define/Groups, Select]
30. DXF/IFC import, Excel/Access/s2k export, reports [File]

---
## E. Gaps to close in a follow-up
- **Edit menu extras:** Mirror, Align, Trim/Extend, Mesh Areas, Show Duplicates (only confirmed by reference), plus Undo/Redo/Copy/Paste.
- **File commands:** Open, Close, Exit, Print Graphics, Capture Picture, and the Export formats other than s2k/mdb/xls.
- **Analyze submenu:** the extras I flagged [unverified].
- **Design codes:** the full per-material code lists.
- **Auto seismic and wind code lists:** the full set of supported codes.
- **Compare-levels tier mapping:** not extractable from the fetched page.
