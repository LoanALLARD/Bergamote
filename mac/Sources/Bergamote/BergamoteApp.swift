import AppKit
import BergamoteKit
import os
import ServiceManagement
import SwiftUI

/// Bergamote vit uniquement dans la barre des menus : pas de fenêtre principale, pas d'icône dans
/// le Dock (`LSUIElement` dans Info.plist). Le camembert s'ouvre depuis n'importe quelle app.
@main
struct BergamoteApp: App {
    @NSApplicationDelegateAdaptor(AppDelegate.self) private var appDelegate

    init() {
        // Avant le premier affichage : les textes viennent du cœur, dans la langue choisie.
        Localization.apply(preference: UserDefaults.standard.string(forKey: Localization.preferenceKey) ?? Localization.systemPreference)
    }

    var body: some Scene {
        MenuBarExtra {
            MenuBarPanel(model: appDelegate.radialMenu.model, updates: appDelegate.updates)
        } label: {
            Image(nsImage: BrandMark.menuBarImage)
        }
        .menuBarExtraStyle(.window)

        Settings {
            SettingsView(updates: appDelegate.updates)
                .environment(appDelegate.folderAccess)
        }
    }
}

/// Démarre la surveillance du geste au lancement : aucune fenêtre n'est nécessaire.
@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate {
    let folderAccess = FolderAccessStore()
    let updates = UpdateChecker()
    private(set) lazy var radialMenu = RadialMenuController(folderAccess: folderAccess)

    func applicationDidFinishLaunching(_ notification: Notification) {
        // Utilitaire de fond : macOS ne doit pas le quitter parce qu'aucune fenêtre n'est ouverte.
        ProcessInfo.processInfo.disableAutomaticTermination("Surveillance du geste du camembert")
        // Pas d'icône dans le Dock, y compris avec `swift run` (binaire sans Info.plist).
        NSApp.setActivationPolicy(.accessory)
        radialMenu.startMonitoring()
        updates.start()
        Logger.wheel.notice("Langue : \(Localization.current, privacy: .public) ; ouverture de session : \(String(describing: SMAppService.mainApp.status.rawValue), privacy: .public)")
    }
}
