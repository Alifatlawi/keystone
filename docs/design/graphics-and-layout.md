# Hardware 3D view and familiar workbench layout — design

Status: approved for implementation (phase after shells). Original artwork and wording only.

## Key API facts (egui/eframe/egui-wgpu 0.37, wgpu 30)
- Device/queue: `eframe::CreationContext::wgpu_render_state` / `Frame::wgpu_render_state()` → `egui_wgpu::RenderState { device, queue, target_format, renderer: Arc<RwLock<Renderer>> }`. Use `eframe::wgpu`, no direct wgpu dependency.
- egui's render pass has no depth attachment (and kittest's never does) → render each model window **offscreen** (MSAA×4 colour + Depth32Float reverse-Z, resolve to `Rgba8Unorm` with an sRGB view), register with `Renderer::register_native_texture` (must be `Rgba8Unorm`, sampled as gamma bytes), draw with `Painter::image`.
- kittest's `build_eframe` shares one `RenderState` with the app, so registered textures render in screenshots; without `.wgpu()` the app must fall back to the wireframe painter.
- wgpu 30: `PipelineLayoutDescriptor { bind_group_layouts: &[Option<&BindGroupLayout>], immediate_size }`, `DepthStencilState { depth_write_enabled: Option<bool>, depth_compare: Option<_> }`, `multiview_mask`, `PollType::Wait`.

## Decisions
| Topic | Decision |
|---|---|
| Rendering | Offscreen per model window; encode all windows in one encoder during `ui()`, submit once; skip when the frame key is unchanged |
| Maths | glam `DMat4`/`DVec3` on the CPU; camera-relative f32 on the GPU |
| Frames | Instanced swept section profiles (`SectionShape::profile()` in core), 64-byte instance with local axes from `local_axes` |
| Shells | Instanced slabs, normal from `shell_axes` formula, ± t/2 |
| Results | Deflections/scalars in storage buffers; animation = uniform write only; contour ramp texture + painter legend |
| Picking | CPU BVH (ray for hover/click with occlusion, projected points for box/crossing) — no GPU readback |
| Wireframe | Existing painter path stays as Wireframe mode and automatic fallback |
| Windows | Up to 4 tiled `ModelWindow`s; active-window fields checked out into `State` so existing code keeps working |
| Overlays | Labels, bubbles, supports, loads, diagrams, snap, selection box drawn by egui painter with the same camera frame |

## Module layout (keystone-app)
`camera.rs` (matrices, ortho/persp, fly), `render/{mod, targets, pipeline, mesh_builder, scene, picking, colormap}.rs`, `render/shaders/*.wgsl`, `layout/{mod, commands, menus, toolbars, icons, windows, status_bar, info_popup}.rs`; core: `SectionShape::profile()`.

## Workbench
- Menus: File, Edit, View, Define, Draw, Select, Assign, Analyze, Display, Design, Options, Tools, Help — data-driven from one `Command` table (label, tooltip, shortcut, icon, enabled, execute). Future items shown disabled ("Planned").
- Top toolbar and left vertical tool strip; icons drawn procedurally with egui painter primitives on a 20×20 grid (no bitmaps); accessible labels kept ("New", "Open", "Save", "Run", "Tables", "3D", "XY", "XZ", "YZ").
- Black viewport background by default; status bar: message · view description · cursor XYZ · coordinate system · units.
- Right-click on an object: information window (geometry, assignments, loads, results).
- Fly-through: WASD/QE, right-drag look, wheel speed, Esc back to orbit.

## Milestones (each compiles, passes tests, verified with the screenshot harness)
0. Baseline screenshots + image comparison helper.
1. Camera on matrices (ortho output identical to today).
2. GPU spike: offscreen target, grid lines, display-mode toggle, `ui_gpu_smoke` + no-GPU fallback test.
3. Section profiles (area/centroid tests) + mesh builder (orientation tests).
4. Solid frames: pipelines, lighting, edges, selection/hover, plane filter, change tracking.
5. CPU picking BVH in both modes.
6. Results on solids, shell slabs, contours with legend.
7. Tiled windows.
8. Familiar workbench: commands, menus, icons, toolbars, status bar, info popup, icon sheet test.
9. Fly-through, transparency (alpha → weighted blended OIT), 100k-element benchmark (≥60 fps orbit, <50 ms rebuild).

## Risks
sRGB view/MSAA support (probe, fall back to gamma-in-shader, MSAA 1); GL/low limits → wireframe; adapter pixel differences in tests (compare with tolerance); overlay alignment (pixel-aligned rects, Nearest filter); points behind the eye in fly mode (`project_checked`); whole-model clone per edit will not scale to 100k (needs command-based undo later).
