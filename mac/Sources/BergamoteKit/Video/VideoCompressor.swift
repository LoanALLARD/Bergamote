import AVFoundation
import BergamoteCoreFFI
import Foundation
import UniformTypeIdentifiers

/// Compresse une vidéo avec AVFoundation : image à l'endroit, réduite, réencodée en H.264 et AAC
/// dans un fichier MP4. La taille et les débits viennent du cœur partagé (`core/src/video.rs`).
/// Les vidéos HDR sont ramenées en couleurs standard, que tous les lecteurs affichent bien. Les
/// métadonnées de l'original (lieu, appareil) ne sont pas recopiées.
struct VideoCompressor: Sendable {
    /// Types de vidéo que cette version de macOS sait ouvrir.
    static let readableTypes = Set(AVURLAsset.audiovisualTypes().compactMap { UTType($0.rawValue) })

    static func canRead(_ type: UTType) -> Bool {
        type.conforms(to: .movie) && readableTypes.contains { type == $0 || type.conforms(to: $0) }
    }

    struct Plan: Equatable {
        let width: Int
        let height: Int
        let videoBitRate: Int
        /// 0 : pas de piste sonore.
        let audioBitRate: Int
    }

    /// Vidéo à produire pour ce niveau, ou `nil` s'il n'y a rien à gagner.
    static func plan(size: CGSize, frameRate: Double, duration: Double, bytes: Int64, hasAudio: Bool, level: String) -> Plan? {
        var out = [UInt32](repeating: 0, count: 4)
        guard bgm_video_plan(
            UInt32(clamping: Int(size.width.rounded())), UInt32(clamping: Int(size.height.rounded())), frameRate, duration,
            UInt64(clamping: bytes), hasAudio, level, &out)
        else { return nil }
        return Plan(width: Int(out[0]), height: Int(out[1]), videoBitRate: Int(out[2]), audioBitRate: Int(out[3]))
    }

    /// Écrit la vidéo compressée dans `output`. Faux, sans rien écrire, s'il n'y a rien à gagner.
    /// `progress` reçoit la part accomplie, de 0 à 1. Annulable comme toute tâche.
    func compress(_ url: URL, to output: URL, level: String, progress: @escaping @Sendable (Double) -> Void) async throws -> Bool {
        let asset = AVURLAsset(url: url, options: [AVURLAssetPreferPreciseDurationAndTimingKey: true])
        let job: VideoJob?
        do {
            job = try await makeJob(asset, bytes: FileConverter.size(of: url), output: output, level: level, progress: progress)
        } catch let error as CancellationError {
            throw error
        } catch {
            throw ConversionError.unreadableVideo(url)
        }
        guard let job else { return false }
        do {
            try await job.run()
        } catch {
            try? FileManager.default.removeItem(at: output)
            if error is CancellationError || Task.isCancelled { throw CancellationError() }
            throw job.failedWhileReading ? ConversionError.unreadableVideo(url) : ConversionError.writeFailed(url)
        }
        return true
    }

    private func makeJob(
        _ asset: AVURLAsset, bytes: Int64, output: URL, level: String, progress: @escaping @Sendable (Double) -> Void
    ) async throws -> VideoJob? {
        guard let video = try await asset.loadTracks(withMediaType: .video).first else { throw ConversionError.unreadableVideo(asset.url) }
        let (naturalSize, transform, rate, minimumFrame) = try await video.load(.naturalSize, .preferredTransform, .nominalFrameRate, .minFrameDuration)
        let duration = try await asset.load(.duration)
        let audio = try await Self.audioTrack(of: asset)

        // Dimensions une fois l'image à l'endroit (un téléphone filme souvent couché, avec une rotation).
        let upright = CGRect(origin: .zero, size: naturalSize).applying(transform)
        guard let plan = Self.plan(
            size: upright.size, frameRate: Double(rate), duration: duration.seconds, bytes: bytes, hasAudio: audio != nil, level: level)
        else { return nil }

        // Image remise à l'endroit et à l'échelle, dans l'espace de couleurs standard.
        let layer = AVMutableVideoCompositionLayerInstruction(assetTrack: video)
        layer.setTransform(
            transform
                .concatenating(CGAffineTransform(translationX: -upright.minX, y: -upright.minY))
                .concatenating(CGAffineTransform(scaleX: CGFloat(plan.width) / upright.width, y: CGFloat(plan.height) / upright.height)),
            at: .zero)
        let instruction = AVMutableVideoCompositionInstruction()
        instruction.timeRange = CMTimeRange(start: .zero, duration: duration)
        instruction.layerInstructions = [layer]
        let composition = AVMutableVideoComposition()
        composition.instructions = [instruction]
        composition.renderSize = CGSize(width: plan.width, height: plan.height)
        // La cadence reste celle de l'original, même irrégulière.
        composition.sourceTrackIDForFrameTiming = video.trackID
        composition.frameDuration = minimumFrame.isValid && minimumFrame.seconds > 0 ? minimumFrame : CMTime(value: 1, timescale: 30)
        composition.colorPrimaries = AVVideoColorPrimaries_ITU_R_709_2
        composition.colorTransferFunction = AVVideoTransferFunction_ITU_R_709_2
        composition.colorYCbCrMatrix = AVVideoYCbCrMatrix_ITU_R_709_2

        let reader = try AVAssetReader(asset: asset)
        let videoOutput = AVAssetReaderVideoCompositionOutput(
            videoTracks: [video],
            videoSettings: [kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange])
        videoOutput.videoComposition = composition
        videoOutput.alwaysCopiesSampleData = false

        let writer = try AVAssetWriter(outputURL: output, fileType: .mp4)
        writer.shouldOptimizeForNetworkUse = true
        let videoInput = AVAssetWriterInput(mediaType: .video, outputSettings: [
            AVVideoCodecKey: AVVideoCodecType.h264,
            AVVideoWidthKey: plan.width,
            AVVideoHeightKey: plan.height,
            AVVideoColorPropertiesKey: [
                AVVideoColorPrimariesKey: AVVideoColorPrimaries_ITU_R_709_2,
                AVVideoTransferFunctionKey: AVVideoTransferFunction_ITU_R_709_2,
                AVVideoYCbCrMatrixKey: AVVideoYCbCrMatrix_ITU_R_709_2,
            ],
            AVVideoCompressionPropertiesKey: [
                AVVideoAverageBitRateKey: plan.videoBitRate,
                AVVideoProfileLevelKey: AVVideoProfileLevelH264HighAutoLevel,
                AVVideoMaxKeyFrameIntervalDurationKey: 4,
            ],
        ])
        videoInput.expectsMediaDataInRealTime = false
        guard reader.canAdd(videoOutput), writer.canAdd(videoInput) else { throw ConversionError.unreadableVideo(asset.url) }
        reader.add(videoOutput)
        writer.add(videoInput)
        var streams = [VideoJob.Stream(output: videoOutput, input: videoInput, reportsProgress: true)]

        if let audio, plan.audioBitRate > 0 {
            let channels = audio.channels
            let audioOutput = AVAssetReaderAudioMixOutput(audioTracks: [audio.track], audioSettings: [
                AVFormatIDKey: kAudioFormatLinearPCM, AVSampleRateKey: 48_000, AVNumberOfChannelsKey: channels,
                AVLinearPCMBitDepthKey: 16, AVLinearPCMIsFloatKey: false, AVLinearPCMIsBigEndianKey: false, AVLinearPCMIsNonInterleaved: false,
            ])
            audioOutput.alwaysCopiesSampleData = false
            let audioInput = AVAssetWriterInput(mediaType: .audio, outputSettings: [
                AVFormatIDKey: kAudioFormatMPEG4AAC, AVSampleRateKey: 48_000, AVNumberOfChannelsKey: channels,
                AVEncoderBitRateKey: channels == 1 ? plan.audioBitRate / 2 : plan.audioBitRate,
            ])
            audioInput.expectsMediaDataInRealTime = false
            if reader.canAdd(audioOutput), writer.canAdd(audioInput) {
                reader.add(audioOutput)
                writer.add(audioInput)
                streams.append(VideoJob.Stream(output: audioOutput, input: audioInput, reportsProgress: false))
            }
        }
        return VideoJob(reader: reader, writer: writer, streams: streams, duration: duration.seconds, progress: progress)
    }

    /// La piste sonore active, en stéréo au plus. Un iPhone récent en enregistre deux pour le même
    /// son : seule la première, lisible partout, est active.
    private static func audioTrack(of asset: AVURLAsset) async throws -> (track: AVAssetTrack, channels: Int)? {
        for track in try await asset.loadTracks(withMediaType: .audio) {
            let (isEnabled, formats) = try await track.load(.isEnabled, .formatDescriptions)
            guard isEnabled, let format = formats.first else { continue }
            let channels = CMAudioFormatDescriptionGetStreamBasicDescription(format)?.pointee.mChannelsPerFrame ?? 2
            return (track, channels == 1 ? 1 : 2)
        }
        return nil
    }
}

/// Un encodage en cours : lit chaque piste et l'écrit, sur sa propre file. Les objets
/// d'AVFoundation ne sont touchés que par la file de leur piste, ou une fois toutes terminées.
private final class VideoJob: @unchecked Sendable {
    struct Stream {
        let output: AVAssetReaderOutput
        let input: AVAssetWriterInput
        let reportsProgress: Bool
    }

    private let reader: AVAssetReader
    private let writer: AVAssetWriter
    private let streams: [Stream]
    private let duration: Double
    private let progress: @Sendable (Double) -> Void
    private let lock = NSLock()
    private var isCancelled = false

    init(reader: AVAssetReader, writer: AVAssetWriter, streams: [Stream], duration: Double, progress: @escaping @Sendable (Double) -> Void) {
        self.reader = reader
        self.writer = writer
        self.streams = streams
        self.duration = duration
        self.progress = progress
    }

    var failedWhileReading: Bool { reader.status == .failed }

    func run() async throws {
        guard reader.startReading() else { throw reader.error ?? CocoaError(.fileReadCorruptFile) }
        guard writer.startWriting() else { throw writer.error ?? CocoaError(.fileWriteUnknown) }
        writer.startSession(atSourceTime: .zero)
        await withTaskCancellationHandler {
            await withCheckedContinuation { (continuation: CheckedContinuation<Void, Never>) in
                let group = DispatchGroup()
                for (index, stream) in streams.enumerated() {
                    group.enter()
                    feed(stream, on: DispatchQueue(label: "bergamote.video.\(index)", qos: .userInitiated)) { group.leave() }
                }
                group.notify(queue: .global(qos: .userInitiated)) { continuation.resume() }
            }
        } onCancel: {
            lock.withLock { isCancelled = true }
        }
        if lock.withLock({ isCancelled }) {
            reader.cancelReading()
            writer.cancelWriting()
            throw CancellationError()
        }
        guard reader.status == .completed else {
            writer.cancelWriting()
            throw reader.error ?? CocoaError(.fileReadCorruptFile)
        }
        await writer.finishWriting()
        guard writer.status == .completed else { throw writer.error ?? CocoaError(.fileWriteUnknown) }
        progress(1)
    }

    /// Recopie une piste au rythme de l'encodeur ; `completion` est appelée une seule fois.
    private func feed(_ stream: Stream, on queue: DispatchQueue, completion: @escaping @Sendable () -> Void) {
        final class State: @unchecked Sendable {
            var isDone = false
            var reported = -1
        }
        let state = State()
        nonisolated(unsafe) let stream = stream
        stream.input.requestMediaDataWhenReady(on: queue) { [self] in
            guard !state.isDone else { return }
            while stream.input.isReadyForMoreMediaData {
                let stopped = lock.withLock { isCancelled }
                guard !stopped, let sample = stream.output.copyNextSampleBuffer(), stream.input.append(sample) else {
                    state.isDone = true
                    stream.input.markAsFinished()
                    completion()
                    return
                }
                guard stream.reportsProgress, duration > 0 else { continue }
                // Un rapport par pour mille : assez pour une barre fluide.
                let reached = Int(CMSampleBufferGetPresentationTimeStamp(sample).seconds / duration * 1000)
                if reached > state.reported {
                    state.reported = reached
                    progress(min(Double(reached) / 1000, 0.999))
                }
            }
        }
    }
}
