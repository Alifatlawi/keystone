import SwiftUI

enum Theme {
    /// Deep steel blue used for actions and highlights.
    static let accent = Color(red: 0.13, green: 0.40, blue: 0.62)
    static let card = Color(uiColor: .secondarySystemGroupedBackground)
    static let background = Color(uiColor: .systemGroupedBackground)

    /// Utilisation colour: comfortable, close to the limit, over the limit.
    static func ratio(_ r: Double) -> Color {
        if r > 1.0 { return Color(red: 0.80, green: 0.22, blue: 0.20) }
        if r > 0.9 { return Color(red: 0.85, green: 0.55, blue: 0.10) }
        return Color(red: 0.20, green: 0.58, blue: 0.36)
    }
}

/// The app's mark: a keystone (wedge-shaped top stone of an arch).
struct KeystoneMark: Shape {
    func path(in rect: CGRect) -> Path {
        var p = Path()
        let inset = rect.width * 0.22
        p.move(to: CGPoint(x: rect.minX, y: rect.minY))
        p.addLine(to: CGPoint(x: rect.maxX, y: rect.minY))
        p.addLine(to: CGPoint(x: rect.maxX - inset, y: rect.maxY))
        p.addLine(to: CGPoint(x: rect.minX + inset, y: rect.maxY))
        p.closeSubpath()
        return p
    }
}

/// Number formatting for result values (SI internally, kN / mm on screen).
enum Fmt {
    static func num(_ v: Double, _ digits: Int = 2) -> String { String(format: "%.\(digits)f", v) }
    static func ms(_ v: Double) -> String { v < 10 ? String(format: "%.2f ms", v) : String(format: "%.1f ms", v) }
    static func kN(_ newtons: Double) -> String { String(format: "%.2f", newtons / 1e3) }
}
