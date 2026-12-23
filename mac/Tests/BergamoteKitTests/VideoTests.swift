import AVFoundation
import Foundation
import Testing
import UniformTypeIdentifiers
@testable import BergamoteKit

/// Compression de vidéos sur `tests/media/portrait.mov`, commune aux trois systèmes : 1,5 s filmée
/// « au téléphone », 1280 × 720 avec une rotation, donc 720 × 1280 à l'endroit ; haut rouge, bas
/// bleu, du son, et un lieu dans ses métadonnées.
@Suite("Camembert : vidéos")
struct VideoTests {
    let folder: URL
    let video: URL

    init() throws {
        folder = try TestFiles.temporaryDirectory()
        let sample = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
            .appendingPathComponent("../../../tests/media/portrait.mov").standardizedFileURL
        video = folder.appendingPathComponent("vacances.mov")
        try FileManager.default.copyItem(at: sample, to: video)
    }

    private func level(_ id: String) throws -> ActionChoice {
        let action = try #require(FileActionCatalog.actions(for: .tools, inputs: [.quickTimeMovie]).first)
        return try #require(action.options.first { $0.id == id })
    }

    /// Couleur moyenne d'un petit carré, en fractions de l'image à l'endroit.
    private func color(in url: URL, x: Double, y: Double) async throws -> (r: Int, g: Int, b: Int) {
        let generator = AVAssetImageGenerator(asset: AVURLAsset(url: url))
        generator.appliesPreferredTrackTransform = true
        let image = try await generator.image(at: CMTime(value: 1, timescale: 2)).image
        // `pixel` compte les lignes depuis le bas.
        let pixel = Images.pixel(of: image, x: Int(Double(image.width) * x), y: Int(Double(image.height) * (1 - y)))
        return (Int(pixel.r), Int(pixel.g), Int(pixel.b))
    }

    @Test func catalogOffersLevelsForVideos() throws {
        for type in [UTType.quickTimeMovie, .mpeg4Movie] {
            let actions = FileActionCatalog.actions(for: .tools, inputs: [type])
            #expect(actions.map(\.operation) == [.compress])
            #expect(actions.first?.options.map(\.id) == ["light", "medium", "strong"])
            #expect(FileActionCatalog.actions(for: .conversion, inputs: [type]).isEmpty)
        }
        #expect(FileActionCatalog.actions(for: .tools, inputs: [.quickTimeMovie, .png]).map(\.operation) == [.compress])
        #expect(FileActionCatalog.actions(for: .tools, inputs: [.mp3]).isEmpty)
    }

    @Test func compressedVideoIsSmallerUprightAndClean() async throws {
        let seen = ProgressLog()
        let report = try await FileConverter().compress([video], choice: level("strong")) { seen.add($0.fraction) }
        let output = try #require(report.outputs.first)
        #expect(output.lastPathComponent == "vacances (compressé).mp4")
        #expect(output.deletingLastPathComponent().path == folder.path)
        #expect(report.before == FileConverter.size(of: video) && report.after == FileConverter.size(of: output))
        #expect(report.after < report.before / 3)
        #expect(report.saving?.contains("→") == true)

        let asset = AVURLAsset(url: output)
        let track = try #require(try await asset.loadTracks(withMediaType: .video).first)
        let (size, transform, rate) = try await track.load(.naturalSize, .preferredTransform, .nominalFrameRate)
        // À l'endroit dans les pixels : plus besoin de rotation.
        #expect(size == CGSize(width: 480, height: 854) && transform.isIdentity)
        #expect(abs(rate - 30) < 1)
        #expect(abs(try await asset.load(.duration).seconds - 1.5) < 0.1)
        #expect(try await asset.loadTracks(withMediaType: .audio).count == 1)
        let (top, bottom) = (try await color(in: output, x: 0.1, y: 0.1), try await color(in: output, x: 0.1, y: 0.95))
        #expect(top.r > 200 && top.b < 60, "haut rouge : \(top)")
        #expect(bottom.b > 200 && bottom.r < 60, "bas bleu : \(bottom)")
        // Le lieu de tournage n'est pas recopié.
        #expect(String(decoding: try Data(contentsOf: video), as: UTF8.self).contains("+48.8584"))
        #expect(!String(decoding: try Data(contentsOf: output), as: UTF8.self).contains("+48.8584"))

        let fractions = seen.values
        #expect(fractions.count > 5 && fractions == fractions.sorted() && (fractions.last ?? 0) > 0.9)
        #expect(try FileManager.default.contentsOfDirectory(atPath: folder.path).count == 2)

        // Déjà compressée : rien à gagner, aucun fichier.
        let again = try await FileConverter().compress([output], choice: level("strong")) { _ in }
        #expect(again.outputs.isEmpty && again.saving == nil)
    }

    @Test func aVideoAndAnImageTogether() async throws {
        let photo = try Images.write(Images.noise(width: 3000, height: 2000), to: folder.appendingPathComponent("photo.png"), type: .png)
        let indexes = ProgressLog()
        let report = try await FileConverter().compress([photo, video], choice: level("medium")) { indexes.add(Double($0.index)) }
        #expect(report.outputs.map(\.lastPathComponent) == ["photo (compressé).jpeg", "vacances (compressé).mp4"])
        #expect(Set(indexes.values) == [0, 1])
    }

    @Test func cancellingLeavesNothingBehind() async throws {
        let (video, choice) = (video, try level("light"))
        let task = Task {
            try await FileConverter().compress([video], choice: choice) { progress in
                // Annulée en plein travail, dès les premières images.
                if progress.fraction > 0.1 { withUnsafeCurrentTask { $0?.cancel() } }
            }
        }
        try await Task.sleep(for: .milliseconds(120))
        task.cancel()
        await #expect(throws: CancellationError.self) { try await task.value }
        #expect(try FileManager.default.contentsOfDirectory(atPath: folder.path) == ["vacances.mov"])
    }

    @Test func aBrokenVideoSaysSo() async throws {
        let broken = folder.appendingPathComponent("abîmée.mp4")
        try Data("pas une vidéo".utf8).write(to: broken)
        do {
            _ = try await FileConverter().compress([broken], choice: level("medium")) { _ in }
            Issue.record("une vidéo illisible doit échouer")
        } catch {
            #expect(error.localizedDescription == "macOS ne sait pas lire la vidéo « abîmée.mp4 »")
        }
        #expect(try FileManager.default.contentsOfDirectory(atPath: folder.path).count == 2)
    }
}

/// Rapports d'avancement, reçus depuis d'autres fils.
private final class ProgressLog: @unchecked Sendable {
    private let lock = NSLock()
    private var stored: [Double] = []
    var values: [Double] { lock.withLock { stored } }
    func add(_ value: Double) { lock.withLock { stored.append(value) } }
}
