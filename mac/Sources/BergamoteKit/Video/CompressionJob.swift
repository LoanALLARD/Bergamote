import BergamoteCoreFFI
import Foundation

/// Avancement d'une compression de plusieurs fichiers.
public struct CompressionProgress: Equatable, Sendable {
    /// Fichier en cours, à partir de 0.
    public let index: Int
    /// Part accomplie de l'ensemble, de 0 à 1, chaque fichier comptant selon son poids.
    public let fraction: Double

    public init(index: Int, fraction: Double) {
        self.index = index
        self.fraction = fraction
    }

    /// « 42 % · encore 2 min » (texte du cœur partagé).
    public static func text(fraction: Double, elapsed: TimeInterval) -> String {
        Core.take(bgm_progress_text(fraction, elapsed)) ?? ""
    }
}

/// Ce qu'une compression a produit.
public struct CompressionReport: Equatable, Sendable {
    public let outputs: [URL]
    /// Poids, en octets, des originaux qui ont donné un fichier, et de ces fichiers.
    public let before: Int64
    public let after: Int64

    /// « 184 Mo → 41 Mo », ou `nil` si rien n'a été produit.
    public var saving: String? {
        outputs.isEmpty ? nil : Core.take(bgm_saving_text(UInt64(clamping: before), UInt64(clamping: after)))
    }
}

extension FileConverter {
    /// Compresse des vidéos (et des images, au même niveau), l'une après l'autre, en rendant compte
    /// de l'avancement. Annulable : le fichier en cours est abandonné, ceux déjà créés restent.
    public func compress(
        _ urls: [URL], choice: ActionChoice?, progress: @escaping @Sendable (CompressionProgress) -> Void
    ) async throws -> CompressionReport {
        let scoped = urls.filter { $0.startAccessingSecurityScopedResource() }
        defer { scoped.forEach { $0.stopAccessingSecurityScopedResource() } }

        let sizes = urls.map { max(Double(Self.size(of: $0)), 1) }
        let total = sizes.reduce(0, +)
        var (done, before, after) = (0.0, Int64(0), Int64(0))
        var outputs: [URL] = []
        for (index, url) in urls.enumerated() {
            try Task.checkCancellation()
            let (start, weight) = (done / total, sizes[index] / total)
            progress(CompressionProgress(index: index, fraction: start))
            let output: URL?
            if FileTypes.contentType(of: url).map(FileCategory.init) == .video {
                output = try await compressVideo(url, choice: choice) { fraction in
                    progress(CompressionProgress(index: index, fraction: start + weight * fraction))
                }
            } else {
                output = try compress(url, choice: choice)
            }
            if let output {
                outputs.append(output)
                before += Self.size(of: url)
                after += Self.size(of: output)
            }
            done += sizes[index]
        }
        return CompressionReport(outputs: outputs, before: before, after: after)
    }

    /// La vidéo est encodée à l'écart, puis posée à côté de l'original une fois complète : on ne
    /// voit jamais un fichier à moitié écrit. `nil` si la compression ne gagne rien.
    private func compressVideo(_ url: URL, choice: ActionChoice?, progress: @escaping @Sendable (Double) -> Void) async throws -> URL? {
        let temporary = FileManager.default.temporaryDirectory.appendingPathComponent("bergamote-\(UUID().uuidString).mp4")
        defer { try? FileManager.default.removeItem(at: temporary) }
        guard try await VideoCompressor().compress(url, to: temporary, level: choice?.id ?? "medium", progress: progress),
              bgm_video_worthwhile(UInt64(clamping: Self.size(of: url)), UInt64(clamping: Self.size(of: temporary)))
        else { return nil }
        let output = uniqueOutputURL(for: url, suffix: choice?.suffix ?? L("suffix.compressed"), type: .mpeg4Movie, extension: "mp4")
        do {
            try FileManager.default.moveItem(at: temporary, to: output)
        } catch {
            throw ConversionError.writeFailed(output)
        }
        return output
    }
}
