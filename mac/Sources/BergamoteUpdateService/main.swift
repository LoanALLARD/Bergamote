import BergamoteCoreFFI
import BergamoteUpdateProtocol
import Foundation

/// Le seul morceau de Bergamote autorisé à se connecter, dans son propre processus et sa propre
/// sandbox (Packaging/UpdateService.entitlements) : il demande à GitHub le numéro de la dernière
/// version, et rien d'autre. Il n'a accès à aucun fichier ; l'app, elle, n'a aucun droit réseau.
/// macOS le lance à la demande et l'arrête quand il ne sert plus.
final class UpdateService: NSObject, UpdateServiceProtocol, NSXPCListenerDelegate, Sendable {
    /// Une réponse de GitHub pèse quelques dizaines de Ko ; au-delà d'1 Mo, on ne la lit pas.
    static let maximumSize = 1 << 20

    func listener(_ listener: NSXPCListener, shouldAcceptNewConnection connection: NSXPCConnection) -> Bool {
        connection.exportedInterface = NSXPCInterface(with: UpdateServiceProtocol.self)
        connection.exportedObject = self
        connection.resume()
        return true
    }

    func latestRelease(reply: @escaping @Sendable (Bool, String?) -> Void) {
        // Ni cookie, ni cache, ni identifiant gardé d'une fois sur l'autre.
        let configuration = URLSessionConfiguration.ephemeral
        configuration.timeoutIntervalForRequest = 15
        configuration.httpAdditionalHeaders = ["User-Agent": "Bergamote", "Accept": "application/vnd.github+json"]
        let session = URLSession(configuration: configuration)
        guard let endpoint = URL(string: String(cString: bgm_update_endpoint())) else { return reply(false, nil) }
        session.dataTask(with: endpoint) { data, response, _ in
            guard response is HTTPURLResponse, let data else { return reply(false, nil) }
            guard data.count <= Self.maximumSize, let release = bgm_update_read(String(decoding: data, as: UTF8.self), "mac-dmg") else {
                return reply(true, nil)
            }
            defer { bgm_string_free(release) }
            reply(true, String(cString: release))
        }.resume()
        session.finishTasksAndInvalidate()
    }
}

let service = UpdateService()
let listener = NSXPCListener.service()
listener.delegate = service
listener.resume()
