import Foundation

/// Ce que l'app demande au composant réseau, seul à avoir le droit de se connecter. L'app ne lui
/// transmet rien : ni fichier, ni réglage, ni adresse.
@objc public protocol UpdateServiceProtocol {
    /// `reached` : GitHub a répondu. `release` : la dernière version, telle que le cœur l'a lue
    /// (`{"version":"0.2.0","url":"https://…"}`), ou `nil` si la réponse est illisible.
    func latestRelease(reply: @escaping @Sendable (_ reached: Bool, _ release: String?) -> Void)
}

public enum UpdateServiceName {
    /// Identifiant du composant, dans `Contents/XPCServices` : celui de l'app, suivi de ce nom.
    public static let suffix = "UpdateCheck"
}
