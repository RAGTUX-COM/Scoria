import SwiftUI

@main
struct ScoriaMobileApp: App {
    @StateObject private var store = VaultStore()

    var body: some Scene {
        WindowGroup {
            ContentView(store: store)
        }
    }
}
