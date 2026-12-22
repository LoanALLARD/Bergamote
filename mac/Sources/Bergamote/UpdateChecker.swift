import AppKit
import BergamoteKit
import Observation
import os

/// Vérifie une fois par jour s'il existe une version plus récente, et la propose dans le panneau
/// de la barre des menus et dans les réglages. Rien ne s'installe tout seul : « Mettre à jour »
/// ouvre le téléchargement dans le navigateur.
///
/// Diagnostic : `open Bergamote.app --args -update.currentVersion 0.0.1` fait comme si la version
/// en place était celle-là.
@MainActor
@Observable
final class UpdateChecker {
    static let enabledKey = "update.enabled"
    static let lastCheckKey = "update.lastCheck"
    static let versionKey = "update.version"
    static let urlKey = "update.url"
    static let currentVersionKey = "update.currentVersion"

    typealias Fetch = @Sendable () async -> UpdateAnswer

    enum Status: Equatable {
        case idle, checking, upToDate, failed
    }

    private(set) var status = Status.idle
    /// La version à proposer, gardée d'un lancement à l'autre jusqu'à ce qu'elle soit installée.
    private(set) var available: AppUpdate?
    let currentVersion: String

    @ObservationIgnored private let defaults: UserDefaults
    @ObservationIgnored private let fetch: Fetch?
    @ObservationIgnored private var watch: Task<Void, Never>?

    /// Faux hors d'un bundle complet (`swift run`) : il n'y a alors rien pour se connecter.
    var canCheck: Bool { fetch != nil }

    init(
        defaults: UserDefaults = .standard,
        currentVersion: String? = nil,
        fetch: Fetch? = UpdateChecker.embeddedService()
    ) {
        self.defaults = defaults
        self.fetch = fetch
        self.currentVersion = currentVersion
            ?? defaults.string(forKey: Self.currentVersionKey)
            ?? Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String
            ?? ""
        if let version = defaults.string(forKey: Self.versionKey), let url = defaults.string(forKey: Self.urlKey) {
            let update = AppUpdate(version: version, url: url)
            available = update.isOffered(over: self.currentVersion) ? update : nil
        }
    }

    /// Le composant réseau embarqué dans l'app ; `nil` hors d'un bundle complet.
    nonisolated static func embeddedService() -> Fetch? {
        guard let client = UpdateServiceClient() else { return nil }
        return { await client.latestRelease() }
    }

    /// Au lancement, puis d'heure en heure : la requête elle-même ne part qu'une fois par jour, ou
    /// à l'heure suivante si le réseau manquait.
    func start() {
        guard watch == nil, canCheck else { return }
        watch = Task { [weak self] in
            while !Task.isCancelled {
                await self?.checkIfDue()
                try? await Task.sleep(for: .seconds(3600))
            }
        }
    }

    func checkIfDue(now: Date = .now) async {
        guard defaults.object(forKey: Self.enabledKey) as? Bool ?? true,
              AppUpdate.isCheckDue(now: now, lastCheck: defaults.object(forKey: Self.lastCheckKey) as? Date)
        else { return }
        await check(now: now)
        // Un échec ne s'affiche que si l'on a demandé la vérification : on réessaiera tout seul.
        if status == .failed { status = .idle }
    }

    func check(now: Date = .now) async {
        guard status != .checking, let fetch else { return }
        status = .checking
        let answer = await fetch()
        if answer != .unreachable { defaults.set(now, forKey: Self.lastCheckKey) }
        guard case .release(let update) = answer else {
            status = .failed
            RadialMenuController.debug("update: no answer (\(answer))")
            return
        }
        available = update.isOffered(over: currentVersion) ? update : nil
        defaults.set(available?.version, forKey: Self.versionKey)
        defaults.set(available?.url, forKey: Self.urlKey)
        status = .upToDate
        Logger.wheel.notice("Mises à jour : dernière version \(update.version, privacy: .public), en place \(self.currentVersion, privacy: .public)")
        RadialMenuController.debug("update: latest \(update.version), current \(currentVersion), \(available == nil ? "up to date" : "offered")")
    }

    /// Ouvre le téléchargement dans le navigateur, qui a le droit de se connecter, lui.
    func openDownload() {
        guard let available, available.isOffered(over: currentVersion), let url = URL(string: available.url) else { return }
        NSWorkspace.shared.open(url)
    }

    /// Ligne d'état des réglages.
    var statusText: String {
        switch status {
        case .checking: L("update.checking")
        case .failed: L("update.failed")
        case .upToDate where available == nil: L("update.up_to_date", ["version": currentVersion])
        case .idle, .upToDate: L("update.current", ["version": currentVersion])
        }
    }
}
