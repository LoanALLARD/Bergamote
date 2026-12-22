import BergamoteCoreFFI
import BergamoteUpdateProtocol
import Foundation

/// Une version publiée et l'adresse où la télécharger.
public struct AppUpdate: Equatable, Sendable, Decodable {
    public let version: String
    public let url: String

    public init(version: String, url: String) {
        self.version = version
        self.url = url
    }

    /// La version telle que le cœur l'a lue dans la réponse de GitHub.
    public init?(json: String) {
        guard let update = try? JSONDecoder().decode(AppUpdate.self, from: Data(json.utf8)) else { return nil }
        self = update
    }

    /// Plus récente que `current`, à une adresse de Bergamote : le cœur en décide.
    public func isOffered(over current: String) -> Bool {
        bgm_update_offered(version, url, current)
    }

    /// Une vérification par jour ; `lastCheck` : dernière réponse reçue, `nil` si aucune.
    public static func isCheckDue(now: Date = .now, lastCheck: Date?) -> Bool {
        bgm_update_due(Int64(now.timeIntervalSince1970), Int64(lastCheck?.timeIntervalSince1970 ?? 0))
    }
}

/// Réponse à « quelle est la dernière version ? ».
public enum UpdateAnswer: Equatable, Sendable {
    case release(AppUpdate)
    /// GitHub a répondu, mais rien d'utilisable.
    case unreadable
    case unreachable
}

/// Interroge le composant réseau embarqué dans l'app (`BergamoteUpdateService`). L'app n'a
/// elle-même aucun droit réseau.
public struct UpdateServiceClient: Sendable {
    private let serviceName: String

    /// `nil` hors d'un bundle qui contient le composant (`swift run`, tests).
    public init?(bundle: Bundle = .main) {
        guard let identifier = bundle.bundleIdentifier else { return nil }
        let name = "\(identifier).\(UpdateServiceName.suffix)"
        let service = bundle.bundleURL.appendingPathComponent("Contents/XPCServices/\(name).xpc")
        guard FileManager.default.fileExists(atPath: service.path) else { return nil }
        serviceName = name
    }

    public func latestRelease() async -> UpdateAnswer {
        let connection = NSXPCConnection(serviceName: serviceName)
        connection.remoteObjectInterface = NSXPCInterface(with: UpdateServiceProtocol.self)
        connection.resume()
        defer { connection.invalidate() }
        // XPC appelle soit la réponse, soit le gestionnaire d'erreur, une seule fois.
        return await withCheckedContinuation { continuation in
            let proxy = connection.remoteObjectProxyWithErrorHandler { _ in continuation.resume(returning: .unreachable) }
            guard let service = proxy as? UpdateServiceProtocol else { return continuation.resume(returning: .unreachable) }
            service.latestRelease { reached, release in
                let update = release.flatMap(AppUpdate.init(json:))
                continuation.resume(returning: update.map(UpdateAnswer.release) ?? (reached ? .unreadable : .unreachable))
            }
        }
    }
}
