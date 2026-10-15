import SwiftUI

@main
struct KeystoneApp: App {
    @StateObject private var store = EngineStore()

    var body: some Scene {
        WindowGroup {
            ContentView()
                .environmentObject(store)
                .tint(Theme.accent)
                .task { await store.start() }
        }
    }
}
