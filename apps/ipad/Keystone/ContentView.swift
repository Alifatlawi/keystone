import SwiftUI

struct ContentView: View {
    @EnvironmentObject var store: EngineStore
    @State private var columns = NavigationSplitViewVisibility.all

    var body: some View {
        NavigationSplitView(columnVisibility: $columns) {
            Sidebar()
        } detail: {
            if let id = store.selection, let entry = store.entries.first(where: { $0.id == id }) {
                ModelDetail(entry: entry)
            } else {
                ContentUnavailableView("No model selected", systemImage: "square.stack.3d.up")
            }
        }
        .navigationSplitViewStyle(.balanced)
    }
}

private struct Sidebar: View {
    @EnvironmentObject var store: EngineStore

    var body: some View {
        List(selection: $store.selection) {
            Section("Example models") {
                ForEach(store.entries) { entry in
                    VStack(alignment: .leading, spacing: 3) {
                        Text(entry.id.capitalized).font(.headline)
                        if let s = entry.summary {
                            Text(s.title).font(.subheadline).foregroundStyle(.secondary)
                            Text("\(s.joints) joints · \(s.frames) frames · \(s.areas) areas")
                                .font(.caption.monospacedDigit()).foregroundStyle(.secondary)
                        } else if let err = entry.error {
                            Text(err).font(.caption).foregroundStyle(.red)
                        }
                    }
                    .padding(.vertical, 2)
                    .tag(entry.id)
                }
            }
            if let status = store.autorunStatus {
                Section { Label(status, systemImage: "bolt.horizontal").font(.footnote) }
            }
        }
        .navigationTitle("Keystone")
        .toolbar {
            ToolbarItem(placement: .topBarLeading) {
                KeystoneMark().fill(Theme.accent).frame(width: 22, height: 16)
                    .accessibilityHidden(true)
            }
        }
    }
}

private struct ModelDetail: View {
    @EnvironmentObject var store: EngineStore
    let entry: ModelEntry

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 20) {
                header
                if let s = entry.summary { counts(s) }
                actions
                if let err = entry.error {
                    Label(err, systemImage: "exclamationmark.triangle").foregroundStyle(.red)
                }
                HStack(alignment: .top, spacing: 20) {
                    AnalysisCard(entry: entry)
                    DesignCard(entry: entry)
                }
                footer
            }
            .padding(24)
        }
        .background(Theme.background)
        .navigationTitle(entry.id.capitalized)
        .navigationBarTitleDisplayMode(.inline)
    }

    private var header: some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(entry.summary?.title ?? entry.id).font(.largeTitle.bold())
            Text("\(entry.url.lastPathComponent) · loaded in \(Fmt.ms(entry.loadMs))")
                .font(.subheadline).foregroundStyle(.secondary)
        }
    }

    private func counts(_ s: ModelSummary) -> some View {
        let items: [(String, UInt64)] = [
            ("Joints", s.joints), ("Frames", s.frames), ("Areas", s.areas),
            ("Load cases", s.loadCases), ("Combos", s.combinations), ("Sections", s.frameSections),
        ]
        return LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 12), count: 6), spacing: 12) {
            ForEach(items, id: \.0) { item in
                VStack(alignment: .leading, spacing: 4) {
                    Text("\(item.1)").font(.title2.weight(.semibold).monospacedDigit())
                    Text(item.0).font(.caption).foregroundStyle(.secondary)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(12)
                .background(Theme.card, in: RoundedRectangle(cornerRadius: 12))
            }
        }
    }

    private var actions: some View {
        HStack(spacing: 12) {
            Button {
                Task { await store.runAnalysis(entry.id) }
            } label: {
                Label("Run analysis", systemImage: "play.fill").frame(minWidth: 150)
            }
            .buttonStyle(.borderedProminent)
            Button {
                Task { await store.runDesign(entry.id) }
            } label: {
                Label("Run design", systemImage: "checkmark.seal").frame(minWidth: 150)
            }
            .buttonStyle(.bordered)
            if let busy = entry.busy {
                ProgressView().padding(.leading, 8)
                Text(busy + "…").foregroundStyle(.secondary)
            }
        }
        .controlSize(.large)
        .disabled(entry.busy != nil || entry.summary == nil)
    }

    private var footer: some View {
        Text("Engine \(engineVersion()) · Rust analysis and design core called from Swift through UniFFI")
            .font(.footnote).foregroundStyle(.secondary)
    }
}

private struct Card<Content: View>: View {
    let title: String
    let systemImage: String
    @ViewBuilder var content: Content

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Label(title, systemImage: systemImage).font(.headline).foregroundStyle(Theme.accent)
            content
        }
        .frame(maxWidth: .infinity, alignment: .topLeading)
        .padding(18)
        .background(Theme.card, in: RoundedRectangle(cornerRadius: 16))
    }
}

private struct Row: View {
    let label: String
    let value: String
    var color: Color = .primary

    var body: some View {
        HStack(alignment: .firstTextBaseline) {
            Text(label).foregroundStyle(.secondary)
            Spacer(minLength: 12)
            Text(value).monospacedDigit().foregroundStyle(color).multilineTextAlignment(.trailing)
        }
        .font(.callout)
    }
}

private struct AnalysisCard: View {
    let entry: ModelEntry

    var body: some View {
        Card(title: "Analysis", systemImage: "waveform.path.ecg") {
            if let a = entry.analysis {
                Row(label: "Equations", value: "\(a.equations)")
                Row(label: "Max displacement", value: "\(Fmt.num(a.maxDisplacement * 1e3, 3)) mm")
                Row(label: "at joint", value: "\(a.maxDisplacementJoint) · \(a.maxDisplacementSource)")
                Divider()
                Row(label: "Solver time", value: Fmt.ms(a.solverMs))
                Row(label: "Call time (last)", value: Fmt.ms(a.totalMs))
                if entry.analysisRuns.count > 1 {
                    Row(label: "Median of \(entry.analysisRuns.count) runs", value: Fmt.ms(median(entry.analysisRuns)))
                }
                if !a.periods.isEmpty {
                    Divider()
                    Text("Periods (s)").font(.subheadline.weight(.medium))
                    Text(a.periods.enumerated().map { "T\($0.offset + 1) \(Fmt.num($0.element, 3))" }.joined(separator: "   "))
                        .font(.callout.monospacedDigit())
                }
                Divider()
                Text("Base reactions (kN)").font(.subheadline.weight(.medium))
                Grid(alignment: .trailing, horizontalSpacing: 14, verticalSpacing: 4) {
                    GridRow {
                        Text("Case").gridColumnAlignment(.leading)
                        Text("FX"); Text("FY"); Text("FZ")
                    }
                    .font(.caption.weight(.semibold)).foregroundStyle(.secondary)
                    ForEach(Array(a.baseReactions.prefix(8).enumerated()), id: \.offset) { _, r in
                        GridRow {
                            Text(r.source).lineLimit(1).gridColumnAlignment(.leading)
                            Text(Fmt.kN(r.fx)); Text(Fmt.kN(r.fy)); Text(Fmt.kN(r.fz))
                        }
                        .font(.caption.monospacedDigit())
                    }
                }
                if a.baseReactions.count > 8 {
                    Text("+ \(a.baseReactions.count - 8) more").font(.caption).foregroundStyle(.secondary)
                }
            } else {
                Text("Not analysed yet.").foregroundStyle(.secondary)
            }
        }
    }
}

private struct DesignCard: View {
    let entry: ModelEntry

    var body: some View {
        Card(title: "Member design", systemImage: "checkmark.seal") {
            if let d = entry.design {
                Row(label: "Codes", value: [d.steelCode, d.concreteCode].compactMap { $0 }.joined(separator: "\n"))
                Row(label: "Members checked", value: "\(d.membersChecked)")
                Row(label: "Failing", value: "\(d.failing)", color: d.failing > 0 ? Theme.ratio(2) : .primary)
                Row(label: "Not checked", value: "\(d.notChecked)")
                if let r = d.maxRatio {
                    Row(label: "Max ratio", value: "\(Fmt.num(r, 3)) · frame \(d.maxRatioMember ?? "")", color: Theme.ratio(r))
                    ProgressView(value: min(r, 1.5), total: 1.5).tint(Theme.ratio(r))
                }
                Divider()
                Row(label: "Design time", value: Fmt.ms(d.designMs))
                if d.analysisMs > 0 {
                    Row(label: "Analysis first", value: Fmt.ms(d.analysisMs))
                }
            } else {
                Text("Design uses the settings saved in the model file.").foregroundStyle(.secondary)
            }
        }
    }
}
