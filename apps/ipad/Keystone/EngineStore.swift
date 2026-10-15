import Foundation
import OSLog
import SwiftUI
import UIKit

/// One bundled example model and what has been computed for it so far.
struct ModelEntry: Identifiable {
    let id: String
    let url: URL
    var summary: ModelSummary?
    var loadMs: Double = 0
    var analysis: AnalysisSummary?
    /// Wall time of every analysis run of this session, ms.
    var analysisRuns: [Double] = []
    var design: DesignSummary?
    var busy: String?
    var error: String?
}

/// Owns the Rust model handles and runs the engine off the main thread.
@MainActor
final class EngineStore: ObservableObject {
    @Published var entries: [ModelEntry] = []
    @Published var selection: String?
    @Published var autorunStatus: String?

    private var models: [String: KeystoneModel] = [:]
    private let log = Logger(subsystem: "dev.keystone.Keystone", category: "engine")
    private let arguments = ProcessInfo.processInfo.arguments

    /// Display order of the bundled examples.
    private static let order = ["portal", "building", "slab"]

    func start() async {
        guard entries.isEmpty else { return }
        let urls = Bundle.main.urls(forResourcesWithExtension: "ksm", subdirectory: "Models") ?? []
        entries = urls
            .map { ModelEntry(id: $0.deletingPathExtension().lastPathComponent, url: $0) }
            .sorted { (Self.order.firstIndex(of: $0.id) ?? 99, $0.id) < (Self.order.firstIndex(of: $1.id) ?? 99, $1.id) }
        selection = entries.first?.id
        for entry in entries {
            await load(entry.id)
        }
        if arguments.contains("-autorun") {
            await autorun()
        }
    }

    func index(_ id: String) -> Int? { entries.firstIndex { $0.id == id } }

    private func load(_ id: String) async {
        guard let i = index(id) else { return }
        let url = entries[i].url
        do {
            let (model, summary, ms) = try await Task.detached(priority: .userInitiated) {
                let t = Date()
                let text = try String(contentsOf: url, encoding: .utf8)
                let model = try loadModel(json: text)
                return (model, model.summary(), Date().timeIntervalSince(t) * 1e3)
            }.value
            models[id] = model
            entries[i].summary = summary
            entries[i].loadMs = ms
        } catch {
            entries[i].error = "\(error)"
        }
    }

    func runAnalysis(_ id: String) async {
        guard let i = index(id), let model = models[id] else { return }
        entries[i].busy = "Analysing"
        entries[i].error = nil
        defer { entries[i].busy = nil }
        do {
            let a = try await Task.detached(priority: .userInitiated) { try model.runAnalysis() }.value
            entries[i].analysis = a
            entries[i].analysisRuns.append(a.totalMs)
            log.info("\(id, privacy: .public): analysis \(a.totalMs, format: .fixed(precision: 1)) ms")
        } catch {
            entries[i].error = "\(error)"
        }
    }

    func runDesign(_ id: String) async {
        guard let i = index(id), let model = models[id] else { return }
        entries[i].busy = "Designing"
        entries[i].error = nil
        defer { entries[i].busy = nil }
        do {
            let d = try await Task.detached(priority: .userInitiated) { try model.runDesign() }.value
            entries[i].design = d
            log.info("\(id, privacy: .public): design \(d.designMs, format: .fixed(precision: 1)) ms")
        } catch {
            entries[i].error = "\(error)"
        }
    }

    // MARK: - Headless run (launch argument -autorun)

    /// Analyses (several times, for timing) and designs every example, then
    /// writes the results to the app's Documents folder:
    /// `autorun.json` (summaries and timings), `results/<model>.json` (full
    /// results, same document as `keystone run --json`) and `autorun.log`.
    func autorun() async {
        let repeats = max(1, Int(argument("-repeats") ?? "") ?? 5)
        let docs = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0]
        let resultsDir = docs.appendingPathComponent("results")
        try? FileManager.default.createDirectory(at: resultsDir, withIntermediateDirectories: true)
        try? FileManager.default.removeItem(at: docs.appendingPathComponent("autorun.done"))
        var lines: [String] = []
        func note(_ s: String) {
            print(s)
            log.info("\(s, privacy: .public)")
            lines.append(s)
        }
        let device = UIDevice.current
        note("Keystone engine \(engineVersion()) on \(device.model), \(device.systemName) \(device.systemVersion), \(ProcessInfo.processInfo.activeProcessorCount) cores, \(repeats) analysis runs per model")

        var records: [[String: Any]] = []
        for entry in entries {
            let id = entry.id
            autorunStatus = "Running \(id)…"
            selection = id
            for _ in 0..<repeats {
                await runAnalysis(id)
            }
            await runDesign(id)
            guard let i = index(id), let model = models[id] else { continue }
            let e = entries[i]
            if let err = e.error { note("\(id): ERROR \(err)") }
            guard let s = e.summary, let a = e.analysis else { continue }
            let json = try? await Task.detached(priority: .userInitiated) { try model.resultsJson() }.value
            if let json {
                try? json.write(to: resultsDir.appendingPathComponent("\(id).json"), atomically: true, encoding: .utf8)
            }
            var rec: [String: Any] = [
                "model": id,
                "title": s.title,
                "joints": s.joints, "frames": s.frames, "areas": s.areas,
                "load_cases": s.loadCases, "combinations": s.combinations,
                "equations": a.equations,
                "load_ms": e.loadMs,
                "analysis_total_ms": e.analysisRuns,
                "analysis_total_ms_median": median(e.analysisRuns),
                "solver_ms_last": a.solverMs,
                "max_displacement_m": a.maxDisplacement,
                "max_displacement_joint": a.maxDisplacementJoint,
                "max_displacement_source": a.maxDisplacementSource,
                "periods_s": a.periods,
                "base_reactions_n": a.baseReactions.map { ["source": $0.source, "fx": $0.fx, "fy": $0.fy, "fz": $0.fz] },
            ]
            if let d = e.design {
                rec["design"] = [
                    "steel_code": d.steelCode ?? NSNull(), "concrete_code": d.concreteCode ?? NSNull(),
                    "members_checked": d.membersChecked, "failing": d.failing, "not_checked": d.notChecked,
                    "max_ratio": d.maxRatio ?? NSNull(), "max_ratio_member": d.maxRatioMember ?? NSNull(),
                    "design_ms": d.designMs,
                ] as [String: Any]
            }
            records.append(rec)
            note(String(format: "%@: %llu joints, %llu frames, %llu areas, %llu equations | analysis median %.1f ms (solver %.1f ms) | max displacement %.4f mm at %@ (%@) | design %@ checked %llu, failing %llu, max ratio %@ in %.1f ms",
                        id, s.joints, s.frames, s.areas, a.equations, median(e.analysisRuns), a.solverMs,
                        a.maxDisplacement * 1e3, a.maxDisplacementJoint, a.maxDisplacementSource,
                        e.design.map { [$0.steelCode, $0.concreteCode].compactMap { $0 }.joined(separator: " + ") } ?? "-",
                        e.design?.membersChecked ?? 0, e.design?.failing ?? 0,
                        e.design?.maxRatio.map { String(format: "%.3f", $0) } ?? "-", e.design?.designMs ?? 0))
        }
        let report: [String: Any] = [
            "engine": engineVersion(),
            "device": device.model, "system": "\(device.systemName) \(device.systemVersion)",
            "cores": ProcessInfo.processInfo.activeProcessorCount,
            "repeats": repeats,
            "models": records,
        ]
        if let data = try? JSONSerialization.data(withJSONObject: report, options: [.prettyPrinted, .sortedKeys]) {
            try? data.write(to: docs.appendingPathComponent("autorun.json"))
        }
        try? (lines.joined(separator: "\n") + "\n").write(to: docs.appendingPathComponent("autorun.log"), atomically: true, encoding: .utf8)
        try? "done\n".write(to: docs.appendingPathComponent("autorun.done"), atomically: true, encoding: .utf8)
        selection = argument("-select") ?? entries.first?.id
        autorunStatus = "Automatic run finished"
    }

    private func argument(_ name: String) -> String? {
        guard let i = arguments.firstIndex(of: name), i + 1 < arguments.count else { return nil }
        return arguments[i + 1]
    }
}

func median(_ values: [Double]) -> Double {
    guard !values.isEmpty else { return 0 }
    let s = values.sorted()
    return s.count % 2 == 1 ? s[s.count / 2] : (s[s.count / 2 - 1] + s[s.count / 2]) / 2
}
